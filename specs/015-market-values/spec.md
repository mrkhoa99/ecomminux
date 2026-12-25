# Feature Specification: Market-specific values

**Feature Branch**: `015-market-values`

**Created**: 2026-12-25

**Status**: Approved

**Map code**: C5. **Needs**: C2 (custom attributes), C4 (markets and channels)

**Input**: User description: "A name can differ by market or channel, with a clear fallback. Languages are part of it."

## User Scenarios & Testing *(mandatory)*

A product has one name and one description today. These are its **normal values**. But a sofa is a "couch" in the United
States, an app needs a shorter description than the website, and shoppers in Switzerland read German, French or Italian.

With this spec, a product can have a **special value** for a market, a channel, a language, or a language in one of these
places. Staff only save what is different. Everything else comes from the normal values, so a product is never without a
name.

**The language comes first, then the place.** The shop has one main language, and the normal values are written in it.
For a shopper who reads French on the Swiss website, the first value that exists is used:

| Step | Language | Place |
|---|---|---|
| 1 | French | the channel "Swiss website" |
| 2 | French | the market "Switzerland" |
| 3 | French | everywhere |
| 4 | main language | the channel "Swiss website" |
| 5 | main language | the market "Switzerland" |
| 6 | main language | everywhere: the normal value |

For a shopper who reads the main language, only steps 4 to 6 count. The same is true for values that are not text, such
as a number or a choice, because they have no language.

### User Story 1 - A different value in one place (Priority: P1)

A staff member calls the sofa "Couch" in the market "United States", and gives it a shorter description in the app.

**Why this priority**: this is the goal of the spec, and it works without any language.

**Independent Test**: save special values for a market and a channel, take them back, and read the product in each channel.

**Acceptance Scenarios**:

1. **Given** the product "Sofa", **When** it gets the name "Couch" in one market, **Then** all channels of that market show "Couch", and the others show "Sofa".
2. **Given** a name for a market and another one for a channel in it, **When** the product is read in that channel, **Then** the name of the channel is used. **When** it is taken back, **Then** the name of the market is used again.
3. **Given** a product with only a special name in a channel, **When** its normal description changes, **Then** the channel shows the new description at once.
4. **Given** a maximum weight of 100 and the choices cotton and wool, **When** a special value of 200 and the choice "steel" are saved, **Then** nothing is saved, and the answer names both fields.

---

### User Story 2 - Translate a product (Priority: P1)

A staff member adds French and German. An agent translates the names and descriptions of 500 products while staff keep
editing them.

**Why this priority**: a shop in more than one country needs it on its first day.

**Independent Test**: add languages, translate a product, and read it in each language and place, for all six steps.

**Acceptance Scenarios**:

1. **Given** the main language English, **When** French is added and a product gets a French name, **Then** readers of French get it in every place, and readers of German, who have no translation yet, get the English one.
2. **Given** a French name for everywhere and an English one for the market "Switzerland", **When** a reader of French opens the Swiss website, **Then** they get the French name.
3. **Given** a product that staff and an agent have both read, **When** staff save a new English description and the agent saves the French name, **Then** both are accepted.
4. **Given** the attribute weight, **When** somebody saves a weight for French, **Then** it is refused, because a number has no language.

---

### User Story 3 - See where a value comes from (Priority: P2)

A shopper reports a wrong name on the Swiss website. A staff member looks up which of the six steps it comes from. Later,
they ask which products have no French name yet.

**Why this priority**: the first two stories work without it, but nobody could find a mistake or a missing translation.

**Independent Test**: read one product for a channel and a language, and the list of products without a translation.

**Acceptance Scenarios**:

1. **Given** a product, a channel and a language, **When** a caller reads them together, **Then** each field shows its value, and the language and place it comes from.
2. **Given** a product with special values, **When** a caller asks for all of them, **Then** they get each one with its language and place.
3. **Given** 3 products of which one has a French name, **When** a caller asks for those without a French name, **Then** they get the other two.

### Edge Cases

- A special value is empty: it is taken back, and the next step decides. A field cannot be hidden in one place.
- A special value is the same as the normal one: it is kept, and stays when the normal one changes.
- A rule of an attribute becomes stricter, or a choice is removed, while a special value uses it: it is refused, as with normal values (C2). The number in the answer includes these products.
- An attribute is taken out of a type, or a product gets another type: special values count like normal ones (C10).
- An attribute is archived: its special values are hidden and kept, and come back with it.
- A required attribute has only a special value: the product still cannot be made active, because other places would have none.
- The market or channel is closed: special values can be saved, so that staff can prepare the opening.
- A language is removed while a product has a value in it: it is refused, and the answer says how many products do.
- The main language is changed while special values with a language exist: it is refused, because the normal values would then have the wrong language.
- A caller asks for a language that the shop does not have: this is refused, and not answered in the main language.
- Two callers change the same product in the same place and language: the second one is refused and must read it again.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: Staff MUST be able to add the languages of the shop, each with a standard code, such as "fr" or "pt-BR", and a name. One of them is the main language. A language MUST NOT be removed, and the main one MUST NOT be changed, while special values depend on it.
- **FR-002**: The name, the description and every product attribute MUST be able to have a special value for a market or a channel.
- **FR-003**: Texts MUST also be able to have a special value for a language, either everywhere or in one market or channel. Other kinds of values MUST NOT have a language.
- **FR-004**: The value for a reader MUST be the first that exists in this order: their language in the channel, the market and everywhere, then the main language in the channel, the market and everywhere. Each field is looked up on its own.
- **FR-005**: Special values MUST follow the same rules as normal ones, whatever callers do at the same moment. Later changes of attributes, choices and types MUST count them too. All problems of a request MUST be named together.
- **FR-006**: One request MUST be able to save and take back several fields of one product, in one place and language. Either all are saved or none.
- **FR-007**: Such a request MUST be refused if the special values of this product in the same place and language have changed since the caller read them. Changes in other places or languages, and of the normal values, MUST NOT get in its way.
- **FR-008**: Callers MUST be able to read a product, and the products of a channel, with the values for a channel and language. For one product, they MUST also be able to see where each value comes from, and all of its special values.
- **FR-009**: Callers MUST be able to list the products without a name in a given language.
- **FR-010**: Managing languages MUST need the permission for markets, saving special values the one to edit products, and reading the one to read them. Every change MUST appear in the change log, and other modules MUST be able to check and refuse special values as they can with normal ones.

### Key Entities

- **Language**: a language that the shop uses. One is the main language.
- **Normal value**: the value of a field without a place, in the main language. It is what C1 and C2 save.
- **Special value**: a value of one field of a product for a place, a language, or both.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: In a shop with a main language, a staff member adds another one and translates a first product with two requests, without a restart.
- **SC-002**: For every combination of the six steps that can have a value, a reader gets the first one that exists.
- **SC-003**: While 10 callers save special values of 1,000 products, choices are removed and limits are changed. At the end, no special value breaks a rule, and no accepted change is lost.
- **SC-004**: With 100,000 products, 50 channels and 5 languages, one product is read for a channel and language in less than 50 milliseconds, and a page of a channel in less than 200 milliseconds.

## Assumptions

- **The right language is worth more than the right place.** A French reader is helped more by a general French text than by a special text in English.
- Languages are optional. A shop with one language never adds any, and can still have values for each market and channel.
- "de" and "de-CH" are two separate languages. One does not fall back to the other. For Swiss German texts, use "de" in the market "Switzerland".
- Every product attribute can have special values. Staff cannot forbid it for one attribute yet.
- Values of variants are the same everywhere, because they describe the thing itself, such as its weight.
- Names of options, choices, attributes and categories, such as "Size" or "Red", are not included. They belong to many products, not to one, and are a separate spec (C11).
- A translation is not marked as old when the normal text changes. A program can find out from the change log.
- The platform does not translate by itself. Agents and people use the same requests.
- Which languages a channel shows, and how the language of a shopper is found, belongs to the pages for shoppers.
- A shop can have up to 50 languages.
- Limiting a translator to some languages, and changing many products in one request (C7), are not included.
- Prices for each market are P1.
