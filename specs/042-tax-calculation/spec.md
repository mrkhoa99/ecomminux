# Feature Specification: Tax calculation

**Feature Branch**: `042-tax-calculation`

**Created**: 2026-12-27

**Status**: Written without separate approval. The maintainer asked for this

**Map code**: T1. **Needs**: F2 (money), C4 (markets), F12 (replaceable services)

**Input**: User description: "Tax is correct for prices with and without tax included."

## User Scenarios & Testing *(mandatory)*

In Europe, a price of EUR 12.00 usually includes the tax already. In the USA, the tax comes on top. The shop must know how much tax is in an
order, for each rate, to the cent.

The checkout does not exist yet (A3). Until then, staff can try a list of variants with a country. The checkout will use the same
calculation.

### User Story 1 - Prices with and without tax (Priority: P1)

A staff member enters 20% for France, and says that the prices of the European market include tax. In the American market they do not.

**Why this priority**: it is what the spec is for.

**Independent Test**: the same goods in two markets with different settings, compared with a calculation by hand.

**Acceptance Scenarios**:

1. **Given** prices with tax and a rate of 20%, **When** goods cost EUR 12.00, **Then** the tax is EUR 2.00, without tax they cost EUR 10.00, and the buyer pays EUR 12.00.
2. **Given** prices without tax and the same rate, **When** goods cost USD 12.00, **Then** the tax is USD 2.40, and the buyer pays USD 14.40.
3. **Given** ten lines of EUR 0.02 each with 20% on top, **When** the tax is calculated, **Then** it is EUR 0.04 together, although it would be nothing for each line alone.
4. **Given** any order, **When** it is calculated, **Then** the parts of all lines and of shipping add up exactly to the totals, and those of each rate too.
5. **Given** a country without rates, or a market without the setting, **When** somebody asks, **Then** this is refused. It never counts as no tax.

---

### User Story 2 - Other rates for some products (Priority: P1)

Books have 5.5% in France and 7% in Germany. In Denmark they have the same rate as everything else.

**Why this priority**: nearly every country with such a tax has more than one rate.

**Independent Test**: products of several classes in several countries.

**Acceptance Scenarios**:

1. **Given** the class "books" with its own rate, **When** an order has books and mugs, **Then** each has its rate, and the answer has a sum for each rate.
2. **Given** a country without a rate for "books", **When** books go there, **Then** they have the standard rate.
3. **Given** a new rate from 1 January on, **When** somebody asks for a moment before and after, **Then** the right one counts, exactly from its start on.

---

### User Story 3 - Tax on shipping (Priority: P2)

Shipping has a tax too. In some countries it has a rate of its own, and in others the rates of what is in the parcel.

**Why this priority**: every order with a parcel needs it, but it has no meaning without the first two.

**Independent Test**: orders with one and several rates, for both settings.

**Acceptance Scenarios**:

1. **Given** a market where shipping has the standard class, **When** a book is sent, **Then** shipping has the standard rate.
2. **Given** a market where shipping goes with the goods, **When** two thirds of the value have 19% and one third 7%, **Then** shipping is split in the same way.

### Edge Cases

- A line costs nothing: its tax is zero.
- All goods cost nothing, and shipping goes with the goods: shipping has the standard rate.
- A rate of 0%: allowed. The answer shows it as a rate of its own.
- Staff take a class away from all countries: its products have the standard rate.
- Two staff members change the rates of a country: the second one must read them again.
- A tax company calculates the tax: another module can replace the calculation. A wrong answer fails the request.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: Staff MUST be able to say for each market whether its prices include tax.
- **FR-002**: Staff MUST be able to set the rates of a country, all together. Each has a class, a percentage with up to 4 decimals, and may have a start. The standard class MUST have a rate without a start.
- **FR-003**: Staff MUST be able to give products a class. Without one, a product is standard. A class without a rate in a country MUST have the standard rate there.
- **FR-004**: Staff MUST be able to say for each market whether shipping has a class, or goes with the goods in proportion to their value.
- **FR-005**: The answer MUST have the price without tax, the tax and the price with tax, for each line, for shipping, for each rate and for all together. They MUST add up exactly.
- **FR-006**: The tax MUST be rounded once for each rate, and a half MUST go up. The parts of the lines MUST come from that sum.
- **FR-007**: A missing rate or setting MUST be refused, and MUST NOT count as zero.
- **FR-008**: Staff MUST be able to try this, now or at a later moment. Other modules MUST be able to use it with their own values. The same input MUST give the same result.
- **FR-009**: Another module MUST be able to replace the calculation. Each answer MUST be checked, and MUST NOT take longer than 5 seconds.
- **FR-010**: Reading and changing MUST have their own permissions. Every change MUST be in the change log.

### Key Entities

- **Tax settings** of a market: do prices include tax, and how is shipping taxed.
- **Tax rates** of a country: a percentage for each class, from a moment on.
- **Tax class**: a group of products with the same rate in each country, such as "books".

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: Not one of at least 10,000 random orders differs from a slow and simple calculation, and all of them add up exactly.
- **SC-002**: An order with 100 lines takes less than 50 ms in 99 of 100 cases.
- **SC-003**: While 10 callers change the rates of one country, no accepted change is lost.

## Assumptions

- The rates come from staff. The platform does not know any, and this spec is not tax advice.
- A rate is for a whole country. States, islands and cities need a module that replaces the calculation.
- The country is the one of the address. Rules for selling to other countries below a limit are the task of whoever enters the rates.
- If prices include tax, a buyer in another country pays the same price, with another tax in it.
- Companies that pay no tax come with customers (U2).
- The values are what the caller gives. The checkout will give them after discounts. When staff try it, it is the price of now.
- Product pages do not say yet whether a price includes tax.
