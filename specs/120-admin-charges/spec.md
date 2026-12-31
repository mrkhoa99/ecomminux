# Feature Specification: Tax, shipping, payment and the seller in the admin

**Created**: 2026-12-31

**Status**: Building

**Map code**: W12. **Needs**: W11 (markets in the admin), T1 (tax), S1 (shipping), Y1 and Y4 (payment), N1 (invoices)

**Input**: "Set up a shop in the admin", second half: how the shop charges and sends. The API can do all of this. Only the pages are missing.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Tax (Priority: P1)

**Independent Test**: a country gets its rates, a rate for later, and a market says that its prices include tax.

**Acceptance Scenarios**:

1. **Given** a country, **When** staff enter its rates, **Then** the list shows which count now, and which begin later.
2. **Given** a new rate from a day on, **When** staff save it, **Then** the old one stays until then.
3. **Given** a market with a country that has no rates, **When** staff open the market, **Then** the page names the country, because nobody there can order.

### User Story 2 - Shipping and payment (Priority: P1)

**Independent Test**: a market gets a method with two prices by weight, and a bank transfer. A shopper can choose the transfer.

**Acceptance Scenarios**:

1. **Given** a market, **When** staff add a shipping method, **Then** it has prices by weight or one for any weight, and can be for only some countries or postcodes.
2. **Given** a market, **When** staff choose its payment methods, **Then** they also choose the order in which buyers see them.
3. **Given** a provider that takes no money, **When** it is chosen, **Then** the page warns that everybody can buy without paying.

### User Story 3 - The seller (Priority: P1)

**Independent Test**: the company is entered, and is on the page of the market.

**Acceptance Scenarios**:

1. **Given** a market without a seller, **When** staff enter one, **Then** the page says before that all confirmed orders without an invoice get one, also old ones.

### Edge Cases

- **Nothing is set yet:** each part says what does not work without it.
- **A text that is no number of grams or days** is refused, and never counts as "any weight".
- **A tax rate begins at a time:** staff enter it in the time zone of their computer, and the page says so.
- **Somebody else has changed it meanwhile:** nothing is saved.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: Each part MUST belong to the module of its API, and stand on the page of a market. Tax rates have a page of their own, because they are not of one market.
- **FR-002**: Each page, part and button MUST need the permission of its request.
- **FR-003**: Amounts and percents MUST be sent as they were written, and never as a number of JavaScript.
- **FR-004**: A change MUST send the version that was read when it began. A start of a tax rate that nobody has changed MUST stay exactly the same.
- **FR-005**: A problem that the shop finds MUST be shown at its field.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: With W10 and W11, a new shop is ready for its first order without the API.
- **SC-002**: `npm run look` measures no problem on the new pages.

## Assumptions

- The tax class and the weight of a product belong to its page, and get their own spec. Until then, prices by weight need weights from the API.
- Trying tax, shipping rates and test payments stays in the API.
- The platform knows no tax rates. Staff are responsible for them.
