# Feature Specification: Markets, channels and locations in the admin

**Created**: 2026-12-31

**Status**: Building

**Map code**: W11. **Needs**: W8 (stock), W10 (prices), C4 (markets and channels), I1 (stock and locations)

**Input**: "Set up a shop in the admin", first half: where the shop sells. Tax, shipping, payment methods and the seller on invoices are the second half, with their own spec. The API can do all of this. Only the pages are missing.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Set up a market (Priority: P1)

**Independent Test**: a new shop gets the euro, its countries and its time zone, and a second market.

**Acceptance Scenarios**:

1. **Given** a shop, **When** staff open "Markets", **Then** they see each market with its currency, its countries, and if it is open.
2. **Given** the codes of countries, **When** staff write them, **Then** the page shows their names before it saves, because CH is not China.
3. **Given** a country that another market has, or a code that is none, **When** staff save, **Then** the problem at the field names the code, and nothing is saved.
4. **Given** a market with prices, **When** staff change its currency, **Then** the shop refuses it, and the reason is at the field.

### User Story 2 - Channels, and opening (Priority: P1)

**Independent Test**: a new channel is opened, then its market, and a shopper can ask for the channel.

**Acceptance Scenarios**:

1. **Given** a market, **When** staff add a channel, **Then** it is closed until they open it.
2. **Given** a closed market, **When** staff open it, **Then** the page first asks, and says what it means. Closing does the same.
3. **Given** a market, **When** staff look at it, **Then** they see if variants have no price there, and which locations send its orders.

### User Story 3 - Locations (Priority: P1)

**Independent Test**: two locations are added, and a market uses them in an order that staff choose.

**Acceptance Scenarios**:

1. **Given** a shop without a location, **When** staff add one, **Then** they can count stock there without the API.
2. **Given** several locations, **When** staff choose the first, second and further choice of a market, **Then** its orders are sent in this order.

### Edge Cases

- **A code never changes.** The page says so before it is saved.
- **Somebody else has changed it meanwhile:** nothing is saved, and the page offers to load it again.
- **A market for all other countries** has no list of its own.
- **No location for a market:** the page says that nothing with stock can be sold there.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: Markets and channels MUST belong to the module `catalog`, and locations to `inventory`. The page of a market MUST have a place, so that other modules show their part of it.
- **FR-002**: Each page, part and button MUST need the permission of its request: `catalog.view`, `catalog.manage_markets`, `inventory.view`, `inventory.manage_locations`, `pricing.view`.
- **FR-003**: A change MUST send the version that was read when it began, and only what is different.
- **FR-004**: Opening or closing a market MUST be confirmed in a dialog that says what it means.
- **FR-005**: A problem with one country or location MUST be shown at its field.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: A new shop gets its market, channel and location without the API.
- **SC-002**: `npm run look` measures no problem on the new pages.

## Assumptions

- Languages, and which product a market or channel offers, get their own specs.
- Nothing can be deleted, as in the API. A market or channel that is not needed is closed.
- The browser gives the names of countries and time zones. The shop decides which ones it knows.
