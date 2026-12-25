# Feature Specification: Categories

**Feature Branch**: `012-categories`

**Created**: 2026-12-25

**Status**: Approved

**Map code**: C3. **Needs**: C1 (products and variants)

**Input**: User description: "A product appears in a category tree, in a chosen order."

## User Scenarios & Testing *(mandatory)*

Shoppers look for products in groups, such as Clothing > Men > T-shirts. Such a group is called a **category**. A category
can have other categories inside it, so together they are a **tree**. Staff decide which products are in a category, and
which one comes first.

### User Story 1 - Build the tree (Priority: P1)

A staff member adds "Clothing", then "Men" and "Women" inside it, and puts "Women" first.

**Why this priority**: products need categories to be in.

**Independent Test**: add, rename, sort and move categories, and read the tree after each step.

**Acceptance Scenarios**:

1. **Given** an empty shop, **When** a staff member adds "Clothing" and then "Men" inside it, **Then** the tree shows both in the right place.
2. **Given** "Men" and "Women" inside "Clothing", **When** "Women" is moved to the first place, **Then** everybody sees that order.
3. **Given** a category with others inside it, **When** it is moved into another one, **Then** everything inside it and all of its products move with it.
4. **Given** "Men" inside "Clothing", **When** a staff member moves "Clothing" into "Men", **Then** it is refused, because a category cannot be inside itself.

---

### User Story 2 - Put products in categories (Priority: P1)

A staff member puts a T-shirt in "T-shirts" and in "Summer sale", and puts the new collection at the top of each.

**Why this priority**: this is the goal of the spec.

**Independent Test**: add, sort and remove products in two categories, and read their lists.

**Acceptance Scenarios**:

1. **Given** a product, **When** it is added to two categories, **Then** it appears in both, and each has its own order.
2. **Given** a category with 5,000 products, **When** a staff member moves one to the first place, or puts it after another one, **Then** only that product changes its place.
3. **Given** a product in a category, **When** it is removed from there, **Then** the product itself and its other categories stay the same.
4. **Given** products in "Men" and in "T-shirts" inside it, **When** a caller asks for the products of "Men", **Then** they get only its own. **When** they also ask for those of the categories inside it, **Then** each product appears once.

---

### User Story 3 - Hide or delete a category (Priority: P2)

Staff prepare "Christmas" in October, show it in December, and delete an old category that nobody needs.

**Why this priority**: the first two stories are useful without it.

**Independent Test**: hide, show and delete a category, and read the tree and its products.

**Acceptance Scenarios**:

1. **Given** a new category, **When** nobody has made it visible, **Then** it is marked as hidden.
2. **Given** a visible category inside a hidden one, **When** the tree is read, **Then** it is marked as not visible to shoppers. Its own setting stays.
3. **Given** a category with others inside it, **When** a staff member deletes it, **Then** it is refused, and the answer says how many there are.
4. **Given** a category with products and nothing inside it, **When** it is deleted, **Then** the products stay, and are only no longer in it.

### Edge Cases

- Two staff members move A into B and B into A at the same moment: one is refused. The tree never has a loop.
- A category is deleted while somebody adds a product or category to it: one of the two is refused. Nothing points to a category that does not exist.
- Two staff members sort the same category at the same moment: both changes are kept, and no two products have the same place.
- A product is put after one that is no longer in the category: it is refused, and nothing changes.
- A product that is already in the category is added again: this is accepted and changes nothing.
- An archived product keeps its places, so that they are back when it is restored. Lists leave it out, unless a caller asks for it.
- Two categories in the same place have the same name: the second one is refused. The same name in different places is fine, such as "Shoes" in "Men" and in "Women".
- A category would be more than 10 levels deep, also because a whole branch is moved: it is refused.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: Staff MUST be able to add, edit, move and delete categories. A category has a name, a description, one parent or none, and a place among its neighbours. An edit MUST be refused if its name, description or visibility has changed since the caller read it.
- **FR-002**: The tree MUST never have a loop or a category without its parent, whatever callers do at the same moment.
- **FR-003**: A product MUST be able to be in many categories, with its own place in each. Without a chosen place, it comes last.
- **FR-004**: Callers MUST be able to put a product or category first, last, or after another one, without sending the whole list.
- **FR-005**: One request MUST be able to add, place or remove up to 1,000 products of a category. Either all changes are saved or none.
- **FR-006**: Callers MUST be able to read the whole tree, the products of a category page by page in their order, and the categories of a product. The products MUST also be readable together with those of all categories inside it, each product once.
- **FR-007**: A category MUST be hidden or visible. A new one is hidden. The tree MUST show whether shoppers can see it, which also needs all categories above it to be visible.
- **FR-008**: Only a category without others inside it can be deleted. Its products MUST stay.
- **FR-009**: Changing the tree MUST need its own permission. Putting products in categories needs the permission to edit products, and reading needs the one to read them.
- **FR-010**: Every change MUST appear in the change log, so that other parts, such as the product index (X1), can follow it.

### Key Entities

- **Category**: a group of products in the tree. It has a name, a description, a parent, a place, and is hidden or visible.
- **Placement**: one product in one category, at one place.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: While 10 callers move categories 1,000 times at random, the tree never has a loop, and no category is lost.
- **SC-002**: While 10 callers add, sort and remove products in the same category, no accepted change is lost and no place is used twice.
- **SC-003**: With 5,000 categories, the whole tree is read in less than 200 milliseconds.
- **SC-004**: In a category with 100,000 products, any page of 100 is read in less than 50 milliseconds, and one product is moved in less than 50 milliseconds.
- **SC-005**: A shop of 100,000 products, each in 3 categories, lists the products of the largest branch with all categories inside it in less than 500 milliseconds for each page.

## Assumptions

- **A category holds only the products that staff put in it.** Categories that fill themselves, such as "everything made of wool", are not included. They need the search (X3).
- There can be several categories at the top. The platform has no hidden "root category".
- A shop can have up to 5,000 categories.
- Being in a category belongs to the category, not to the product. It does not change the version of the product, so staff can sort a category while others edit its products.
- A category is deleted and not archived, because no order or price depends on it. The audit record (F7) still shows who deleted it.
- Whether shoppers can see a category is only saved here. The pages that shoppers read come later (C4, X1).
- A different tree or order for each market is C4. Names in several languages and web addresses such as `/men/t-shirts` are C5. Images are C6.
- Categories do not have custom attributes. C2 is only for products and variants.
- Sorting by price or by best sellers is X3 and P4.
