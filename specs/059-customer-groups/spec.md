# Feature Specification: Customer groups

**Feature Branch**: `059-customer-groups`

**Created**: 2026-12-28

**Status**: Written without separate approval. The maintainer asked for this

**Map code**: U2. **Needs**: U1 (customer accounts)

**Input**: User description: "Staff can put customers in groups, such as wholesale."

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Make groups (Priority: P1)

A shop sells to shoppers and to other shops. A new shop has the groups "General", "Wholesale", "Retailer" and "VIP". Staff change them, and make their own.

**Why this priority**: without groups, nobody can be in one.

**Independent Test**: add, rename, list and delete groups.

**Acceptance Scenarios**:

1. **Given** a new shop, **When** staff look at the groups, **Then** they see General, Wholesale, Retailer and VIP.
   **When** they add one with a code and a name, **Then** it is in the list too.
2. **Given** a group, **When** two people rename it, **Then** the second one is told that somebody else was first.
3. **Given** a group with customers, **When** staff delete it, **Then** it is refused. An empty one is deleted, but never General.

---

### User Story 2 - Find customers and put them in a group (Priority: P1)

Staff look up a customer by the address, and put them in the group.

**Why this priority**: it is what the spec is for.

**Independent Test**: register customers, find them, and move them between groups.

**Acceptance Scenarios**:

1. **Given** customers, **When** staff search for an address or a group, **Then** they see who it is, and since when.
2. **Given** up to 1,000 customers, **When** staff put them in a group, **Then** all are in it, or none if one of them does not exist.
3. **Given** a customer in a group, **When** staff choose another group, **Then** the old one does not count any more.
4. **Given** a customer in a group, **When** another module asks, **Then** it gets the group.

### Edge Cases

- Somebody deletes a group while somebody else puts a customer in it: one of them is refused, and no customer is in a group that does not exist.
- A new customer is in General, and so is everybody who had an account before there were groups.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: Staff with a permission MUST be able to add, rename and delete groups. A group has a code, which never changes, and a name.
- **FR-002**: A code MUST be there only once. A new shop MUST have the groups `general`, `wholesale`, `retailer` and `vip`.
- **FR-003**: A group with customers MUST NOT be deleted, and `general` never. It can be renamed.
- **FR-004**: A customer MUST always be in exactly one group. A new customer MUST be in `general`.
- **FR-005**: Staff MUST be able to put up to 1,000 customers in a group at once. Either all are saved or none.
- **FR-006**: Staff with another permission MUST be able to list customers, and to search by address and group.
- **FR-007**: An edit of an old version of a group MUST be refused.
- **FR-008**: Each change MUST be in the change log.
- **FR-009**: Other modules MUST be able to ask for the group of a customer.
- **FR-010**: A customer MUST NOT see the group.

### Key Entities

- **Group**: a code and a name, such as `wholesale`.
- **Customer**: is always in one group.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: After many people delete groups and move customers at once, every customer is in a group that exists.
- **SC-002**: With a million customers, a page of a group is there in less than 50 milliseconds.

## Assumptions

- **One group for each customer.** With several, two prices could fit, and nobody could say which one counts. Magento does the same.
- The name of a group is for staff, and can be something like "Pays late". So customers do not see it.
- The first groups have no effect until a price uses them. A deleted one does not come back.
- A guest has no account, and so no group. P5 decides which prices guests see.
- Prices for a group are P5, and promotions for a group come later.
- Customers do not choose a group themselves.
