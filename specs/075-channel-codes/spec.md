# Feature Specification: Channels by their code, and a default channel

**Feature Branch**: `075-channel-codes`

**Created**: 2026-12-29

**Status**: Done. Written without separate approval. The decisions of the maintainer are in it

**Map code**: C17. **Needs**: C4 (markets and channels), O2 (orders)

**Input**: User description: "it's better to add the channel code, not id", "we should have a default channel, the code should be 'default'", "USD as default currency", and "a default store will need to define some required attribute values, such as channel code, currency code, language code, timezone, customer group".

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Start without setting anything up (Priority: P1)

A developer starts a new shop and wants to sell. A channel is there, with everything that it needs.

**Why this priority**: today a new shop must first get a market, a channel and a language, and nothing says so.

**Independent Test**: set up an empty database, add a product with a price, open the channel, and place an order.

**Acceptance Scenarios**:

1. **Given** a new shop, **When** staff look at the channels, **Then** there is one with the code `default` and the values below.
2. **Given** an existing shop with channels, **When** it gets this version, **Then** its channels, prices and orders are as before.
3. **Given** the channel `default`, **When** somebody wants to remove it, **Then** it is refused. It can be closed.

---

### User Story 2 - Name a channel by its code (Priority: P1)

A storefront for France sends `fr` in each request. The same storefront works with the test shop and with the real one.

**Why this priority**: IDs differ between shops, and nobody can read them.

**Independent Test**: call every address that has a channel with a code, with a wrong code, and with an ID.

**Acceptance Scenarios**:

1. **Given** an open channel `fr`, **When** a client calls `/v1/cart/channels/fr`, **Then** it gets the cart of this channel.
2. **Given** a search without a channel, **When** it is answered, **Then** it has the products of `default`.
3. **Given** a wrong code, or a closed channel, **When** a client uses it, **Then** the answer is 404, and never the default channel.

---

### User Story 3 - A storefront asks about its channel (Priority: P2)

A storefront knows only its code. It asks for the currency, and the languages without an access key. The time zone comes with C16.

**Why this priority**: these values can also be written into the storefront.

**Independent Test**: ask for an open, a closed and an unknown channel without a key.

**Acceptance Scenarios**:

1. **Given** an open channel, **When** anybody asks for it by its code, **Then** they get its values, and nothing that is only for staff.

## The values of the default channel

| Value | At first | Can staff change it? |
|---|---|---|
| Code of the channel and its market | `default` | No |
| Currency | `USD` | Until the first price, promotion, shipping method or order. Then never, as for every market |
| Main language | `en` | Until something is translated |
| Time zone | `UTC` | Always. It comes with C16 |
| Group of new customers | `general` | No. It is the same in every channel, as today |
| Countries | All that no other market has | By adding other markets |

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: A new shop MUST have a market, a channel and a language with the values above.
- **FR-002**: A shop that has a market already MUST NOT get a default one, and nothing of it may change.
- **FR-003**: Clients MUST name a channel by its code in every address, parameter and input. An ID MUST NOT work, because a code can also be a number.
- **FR-004**: A request in which the channel is a parameter MUST use `default` if it names none. Where the channel is part of the address, it stays required.
- **FR-005**: An unknown or closed channel MUST be answered with 404, also `default`.
- **FR-006**: Staff MUST be able to change the currency of a market while it has no price, promotion, shipping method or order.
- **FR-007**: Every new customer MUST be in the group `general`, in every channel. Only staff with the permission MUST be able to put a customer in another group, such as `wholesale`.
- **FR-008**: Anybody MUST be able to read the code, name, currency and languages of an open channel.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: After the set-up of a new shop, 5 requests are enough before a product can be found: add it, make it active, give it a price, and open the market and the channel.
- **SC-002**: No request of a storefront and no guide has the ID of a channel any more, except for settings.
- **SC-003**: Finding a channel by its code makes a request at most 1 millisecond slower.

## Assumptions

- A channel has no customer group of its own. The maintainer decided this, because otherwise anybody could get wholesale prices by opening a certain channel.
- The default channel and its market start closed. Nobody sees a shop that is not ready.
- Markets are named by their ID as before. Only staff use them.
- A setting for one channel keeps the ID, such as `catalog.channel:1`. The module `setting` does not know what a channel is. The list of channels has the ID for this.
- The time zone of a channel comes with C16.
- No real shop uses the API yet, so version 1 changes and there is no old version beside it.
