# Feature Specification: Load more than products

**Feature Branch**: `022-load-places`

**Created**: 2026-12-26

**Status**: Written without separate approval. The maintainer asked for the work to go on

**Map code**: C13. **Needs**: C3 (categories), C4 and C5 (markets and their values), C7 (bulk changes)

**Input**: User description: "A file can also bring categories, markets and translations."

## User Scenarios & Testing *(mandatory)*

C7 loads products from a file. But a merchant with 20,000 products then still has to put each one into its categories, say
in which markets it is sold, and enter its translations. The other program often knows all of this.

With this spec, a line of the file can say it. Everything of a line is saved together, or nothing.

The map had images in this spec too. They come from web addresses, so they need rules for the network and for safety. They
get their own spec: C14 Load images.

The users of this spec are developers of programs that send files.

### User Story 1 - Put products into categories (Priority: P1)

A line says that a T-shirt belongs to "Clothes", "T-shirts". The product is there after the load. Next month it is no
longer a new product, so a line takes it out of "New".

**Why this priority**: shoppers find products through categories. This is the most work by hand.

**Independent Test**: load a file with paths of categories, and read the categories.

**Acceptance Scenarios**:

1. **Given** a category "T-shirts" inside "Clothes", **When** a line names this path, **Then** the product is in it, after those that were there.
2. **Given** a product in a category where staff have chosen its place, **When** the file is loaded again, **Then** it stays at this place.
3. **Given** a product that staff have also put into "Sale", **When** a file does not name "Sale", **Then** it stays there. **When** the line says that it is not in "Sale", **Then** it is taken out.
4. **Given** a path that does not exist, **When** the line is loaded, **Then** it is refused, and the answer names the path.

---

### User Story 2 - Bring translations and values of markets (Priority: P1)

A line has the French name and description, and another name for Switzerland.

**Why this priority**: a shop in several languages has more texts than products. They nearly always come from another program.

**Independent Test**: load a file with values for languages, markets and channels, and read the products there.

**Acceptance Scenarios**:

1. **Given** a line with a French name, **When** it is loaded, **Then** a French reader sees it, and the others see the normal name.
2. **Given** French texts that staff have written, **When** a line has only a French name, **Then** the French description stays.
3. **Given** a value that breaks a rule of C5, such as an unknown language, **When** the line is loaded, **Then** it is refused with the place in the line.

---

### User Story 3 - Say where a product is sold (Priority: P2)

A line says that a product is sold in the market "eu", but not on the website "eu_outlet".

**Why this priority**: useful for shops with several markets. Many shops have one, where a rule for all products is enough.

**Independent Test**: load a file with settings for markets and channels, and read their products.

**Acceptance Scenarios**:

1. **Given** a line that says "yes" for a market, **When** it is loaded, **Then** the market offers the product.
2. **Given** a line that says "default", **When** it is loaded, **Then** the market or channel follows its normal rule again.

### Edge Cases

- A line has a mistake in a category and none in the product: nothing of the line is saved.
- The same category, or the same place for values, is twice in a line: the line is refused.
- Staff change a category, a setting or a text between two loads of the same file: the file wins for what it contains, as in C7.
- Staff rename a category: the old path no longer exists, so the next load refuses these lines.
- Staff delete a category while a file is loaded: the lines before are in it, and the lines after are refused.
- A new product gets everything of its line at once. Nobody sees it without its categories.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: A line MUST be able to name categories by their path, from the top of the tree. Capital letters MUST NOT count, as for the names of categories. The product MUST be added at the end of each one where it is not yet.
- **FR-002**: A line MUST be able to name categories that the product is taken out of. Categories that it does not name MUST stay as they are.
- **FR-003**: A line MUST be able to give a name, a description and attributes for a market, a channel, a language, or a language in a market or channel. The rules of C5 MUST count, and what is missing MUST stay.
- **FR-004**: A line MUST be able to say for markets and channels whether they offer the product, or follow their normal rule.
- **FR-005**: Markets, channels and languages MUST be named by their code.
- **FR-006**: Everything of a line MUST be saved together or not at all. A refused line MUST name its problems, each with its place in the line.
- **FR-007**: A line MUST NOT create categories, markets, channels or languages. Those need other permissions.
- **FR-008**: A line that changes nothing MUST be "unchanged", without an entry in the change log. If staff have changed something that the line contains, the next load MUST set it again.
- **FR-009**: The change log MUST have the same entries as when staff make these changes.

### Key Entities

- **Path**: the names of a category and of all those around it, such as "Clothes", "T-shirts".
- **Line**: one product of a file, see C7.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: A file with 20,000 products, each with 2 categories, 2 languages and 1 market, is loaded in less than 5 minutes. Loading it again without changes takes less than 30 seconds.
- **SC-002**: While 5 callers load overlapping files and 5 others change the same categories, settings and texts, no change of something that is not in the files is lost, and nobody waits for ever.

## Assumptions

- **Categories must exist.** A mistake in a path would otherwise create a new category, and nobody would notice. A program can create them first with the requests of C3.
- **Categories are only added,** unless the line says that a product is not in one. This is the same rule as in C7: what is missing stays.
- The order inside a category cannot come from the file. New products come last.
- Translations of options, choices, attributes and categories (C11) belong to the shop and not to a product, so they are not in this file.
- All mistakes of the product, the paths and the codes are named together. Mistakes in values for a market or language are named when those are right.
