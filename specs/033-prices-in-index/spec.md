# Feature Specification: Prices in the index

**Feature Branch**: `033-prices-in-index`

**Created**: 2026-12-27

**Status**: Written without separate approval. The maintainer asked for this

**Map code**: P4. **Needs**: P1 (base prices), X1 (product index). It also uses P2 (price lists), X3 (search and filters), X5 (filter counts) and X4 (response cache), which are done

**Input**: User description: "Lists can be sorted and filtered by price."

## User Scenarios & Testing *(mandatory)*

Staff can set prices and prepare sales, but shoppers do not see them yet. With this spec, each product in a list has its price, and a
shopper can sort and filter by it.

The **price of a product** is the lowest price for one piece among its variants for sale, in the market of the channel. If another variant costs more, the
answer says so, and a storefront can write "from EUR 19.90".

### User Story 1 - See and sort by price (Priority: P1)

A shopper opens the category "Mugs", sees what each one costs, and puts the cheapest first.

**Why this priority**: a list without prices does not help anybody to choose.

**Independent Test**: give prices to some products in two markets, and read lists in each order.

**Acceptance Scenarios**:

1. **Given** a product with variants for EUR 19.90 and 24.90, **When** a visitor reads a list, **Then** its price is EUR 19.90, and the answer says that others cost more.
2. **Given** a market with the euro and one with the yen, **When** a visitor reads lists in a channel of each, **Then** the prices are those of its market.
3. **Given** a list, **When** a visitor sorts it by the lowest or the highest price, **Then** products without a price come last in both, and reading all pages gives each product once.
4. **Given** a variant that is archived, or a price that counts only from 10 pieces on, **When** a visitor reads a list, **Then** neither has an effect on the price.

---

### User Story 2 - Filter by price (Priority: P1)

A shopper wants a mug in size L for at most EUR 15.

**Why this priority**: it is the filter that shoppers use most.

**Independent Test**: random products, prices and requests. The answer is equal to that of a slow and simple program.

**Acceptance Scenarios**:

1. **Given** a filter from one price to another, **When** a visitor uses it, **Then** both ends belong to it, and a product without a price is not in the list.
2. **Given** a filter for size L and one for at most EUR 15, **When** a product has L for EUR 18 and S for EUR 12, **Then** it is not in the list.
3. **Given** the filters of a list, **When** a visitor asks for them, **Then** they also get the lowest and the highest price, and the number of products with a price. The price filter itself does not count for that, and all others do.

---

### User Story 3 - Right at every moment (Priority: P1)

A sale begins on Friday at 00:00. From this moment on, all lists have its prices, although nobody has changed anything.

**Why this priority**: a wrong price costs trust, and in some countries a fine.

**Independent Test**: prepare a sale that begins in a few seconds, and read kept pages before and after its start and its end.

**Acceptance Scenarios**:

1. **Given** a sale in the future, **When** it begins or ends, **Then** all lists, orders, filters and kept pages are right within a second, also if no worker is running.
2. **Given** a changed price, price or period of a list, **When** it is saved, **Then** the lists have it within two seconds.
3. **Given** kept pages, **When** a price changes, **Then** the pages that show the product, or that are sorted or filtered by price in its categories, are made again. No others are.
4. **Given** a price list that only gets another name, **When** it is saved, **Then** no product is written again.

### Edge Cases

- A product without any price is in the lists as before, with no price. The cart must refuse it.
- A price of zero is a price. It means free, and comes first.
- Two sales overlap, or one begins at the moment when the other one ends: the lowest price counts at each moment, without a gap.
- A sale changes only the price of a dearer variant: the price of the product stays, but the filter knows the new one.
- A filter for a price that is not a number, or with more decimals than a price can have: refused, with the name of the field.
- The index is being built again when a sale begins: both copies have the right prices.
- The shop is updated to this version: the lists answer that the client should try again later, until the index is built with prices.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: Each product in a list MUST have its price in the market of the channel, or say that it has none, and whether another variant costs more.
- **FR-002**: The price MUST be the lowest one for one piece that counts at this moment among the variants for sale. It MUST be the same as in P2.
- **FR-003**: A visitor MUST be able to sort by the lowest and by the highest price. Products without a price MUST come last.
- **FR-004**: A visitor MUST be able to filter from one price to another. One variant MUST fulfil this filter and all other filters for variants.
- **FR-005**: The filters of a list MUST have the lowest and highest price, and how many products have one, by the rules of X5.
- **FR-006**: The start and end of a price list MUST have their effect at that moment, without any work at that moment.
- **FR-007**: A change of a price or a period MUST reach the index without a rebuild. A change that no shopper can see MUST NOT cause work for products.
- **FR-008**: No kept answer may be given for more than a second after a price that it depends on begins or ends.
- **FR-009**: A change of a price MUST clear only the kept pages that it can change.
- **FR-010**: Nobody MUST be able to learn a future price through a list.

### Key Entities

- **Period**: a time in which a price of a product or variant stays the same. The index has all of them, from now on.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: For 1,000 random requests at different moments, the answer is the same as that of a slow and simple program.
- **SC-002**: In a shop with 200,000 products, 4 channels and 2 languages, a page of 24 products takes at most 50 ms in 95 of 100 requests of a usual kind, also sorted or filtered by price. The slowest request takes less than 2 seconds.
- **SC-003**: The filters of a category with 5,000 products still take at most 300 ms in 95 of 100 requests, and the slowest request less than 3 seconds.
- **SC-004**: After the period of a price list with 10,000 prices is changed, the index is right within 30 seconds.

## Assumptions

- **The price in a list is always that of the cheapest variant,** also if a filter finds another one. A list with the filter "size L" can say "from EUR 12", although L costs EUR 18. The product page shows the price of each variant.
- **The former price is not in the lists.** P3 gives it together with the reasons for a price. A list must not announce a reduction before that.
- Whether a price includes tax is the subject of T1.
- Staff see future prices in `pricing`, and not in the answer about the index, because that needs another permission.
- Prices for customer groups (P5) will need a decision about shared pages.
