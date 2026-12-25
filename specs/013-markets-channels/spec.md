# Feature Specification: Markets and channels

**Feature Branch**: `013-markets-channels`

**Created**: 2026-12-25

**Status**: Approved

**Map code**: C4. **Needs**: C1 (products and variants)

**Input**: User description: "A product can be sold in one market and hidden in another."

## User Scenarios & Testing *(mandatory)*

A **market** is where a shop sells, such as "Europe" with the euro, or "Japan" with the yen. A **channel** is how it sells
there, such as the website, an app or a marketplace. Each channel belongs to one market.

Not every product is for every place. A heater with a European plug is not for Japan, and some products are only on the
website. Staff decide this for a whole market, and can make an exception for one channel.

### User Story 1 - Set up markets and channels (Priority: P1)

A staff member adds the market "Europe" with the euro and its countries, and the channel "EU website" in it. When
everything is ready, they open both.

**Why this priority**: the other stories need a market.

**Independent Test**: add markets and channels, edit and open them, and read the lists.

**Acceptance Scenarios**:

1. **Given** a running shop, **When** a staff member adds a market and a channel, **Then** both exist at once and are closed.
2. **Given** a market with France, **When** another market is added with France, "UK" and a code that is already used, **Then** nothing is saved, and the answer names all three problems. The code of the United Kingdom is GB.
3. **Given** a market, **When** somebody tries to change its currency or code, **Then** there is no way to do that, because prices and orders will rely on them.

---

### User Story 2 - Sell a product here and not there (Priority: P1)

A staff member takes the heater out of the market "Japan", and puts 200 products only on the EU website.

**Why this priority**: this is the goal of the spec.

**Independent Test**: change the setting of products for a market and a channel, and read where they are offered.

**Acceptance Scenarios**:

1. **Given** a product that is offered in two markets, **When** a staff member takes it out of one, **Then** it is still offered in the other.
2. **Given** a product that is not offered in a market, **When** it is offered in one channel of that market, **Then** only that channel offers it.
3. **Given** a market that offers only chosen products, **When** a new product is added, **Then** that market does not offer it until staff choose it.
4. **Given** 1,000 products, **When** one request takes them all out of a market, **Then** all are changed or none.

---

### User Story 3 - See what is for sale where (Priority: P2)

Before the opening, a staff member looks at everything that the EU website will sell, and asks why one product is missing.

**Why this priority**: the first two stories work without it, but nobody can check them.

**Independent Test**: read the products of a channel and the places of a product, for each reason why it is not for sale.

**Acceptance Scenarios**:

1. **Given** a channel that is still closed, **When** its products are read, **Then** the list has what it will sell after the opening.
2. **Given** a product, **When** its places are read, **Then** each channel shows whether it offers the product, whether it is for sale now, and which settings decide this.

### Edge Cases

- Two staff members put the same country in two markets at the same moment: one is refused.
- A market is closed: nothing in it is for sale, but all settings stay.
- The setting of a channel is taken back: the channel follows its market again.
- A market changes from "all products" to "only chosen ones": products with their own setting keep it, and the others follow.
- An archived product or a draft: it keeps its settings, but is not for sale and not in the list of a channel.
- Two callers change the same products for different channels at the same moment: both changes are kept.
- A list of products has an ID that does not exist: nothing is changed, and the answer names it.
- A country is in no market: this is allowed. The shop does not sell there.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: Staff MUST be able to add and edit markets. A market has a name, one currency, a list of countries, and a code. The code and the currency never change.
- **FR-002**: A country MUST be in at most one market, whatever callers do at the same moment.
- **FR-003**: Staff MUST be able to add and edit channels. A channel has a name, a code, and belongs to one market. The code and the market never change.
- **FR-004**: Markets and channels MUST be open or closed. New ones are closed. They MUST NOT be deleted.
- **FR-005**: A market MUST offer either all products or only chosen ones, when a product has no setting of its own.
- **FR-006**: Staff MUST be able to offer a product, or not, in a market or a channel, and to take this setting back. The setting of the channel comes first, then that of the market, then FR-005.
- **FR-007**: One request MUST be able to change up to 1,000 products for one market or channel. Either all are changed or none.
- **FR-008**: Callers MUST be able to read the products that a channel offers page by page, and the settings and result of one product in all channels. A product is for sale only if it is active and offered, and the channel and its market are open.
- **FR-009**: Changing markets and channels MUST need its own permission. The settings of products need the permission to edit products, and reading needs the one to read them.
- **FR-010**: An edit of a market or channel MUST be refused if it has changed since the caller read it. Every change MUST appear in the change log, those of products for each product that really changed.

### Key Entities

- **Market**: a group of countries with one currency.
- **Channel**: one way to sell in a market.
- **Offer setting**: whether a market or channel offers one product. Without it, the next level decides.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: A market with a channel is added, opened, and offers all active products after four requests.
- **SC-002**: While 10 callers change 1,000 settings of the same products, no accepted change is lost, and each one is in the change log.
- **SC-003**: With 100,000 products and 50 channels, a page of a channel is read in less than 200 milliseconds, and all places of one product in less than 50 milliseconds.
- **SC-004**: In the same shop, one request with 1,000 products takes less than 1 second.

## Assumptions

- **Settings are looked up in the order channel, market, default.** Names and other values for each market (C5) will use the same order.
- A channel belongs to one market, so it has one currency. A website for two markets is two channels.
- Settings are for products, not for single variants. A variant that is not sold anywhere can be archived.
- A shop can have up to 250 markets and 500 channels.
- Being offered does not change the version of the product, so staff can edit it at the same time.
- Categories (C3) are the same in all markets. A category without products for sale can be left out by the page that shows it.
- Finding the market of a shopper, for example by country or web address, belongs to the pages for shoppers. This spec only saves the countries.
- Prices for each market are P1, stock is I1, and languages are C5.
- Limiting staff to certain markets is not included.
