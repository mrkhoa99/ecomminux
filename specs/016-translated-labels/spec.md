# Feature Specification: Translated labels

**Feature Branch**: `016-translated-labels`

**Created**: 2026-12-25

**Status**: Approved

**Map code**: C11. **Needs**: C3 (categories), C5 (market-specific values)

**Input**: User description: "Names of options, choices, attributes and categories can be translated."

## User Scenarios & Testing *(mandatory)*

Since C5, a product can have a French name. But the page around it is still English: the category is "Shoes", the option
is "Size", and the material is "Leather". These texts are **labels**. This spec translates them, so that a reader of
French gets a page that is French in every part.

There are two kinds of labels, because they are saved in two ways:

| Label | Where it is today | How it is translated |
|---|---|---|
| Name of an attribute, name of a choice, name and description of a category | Once, used by many products | On the attribute or category itself |
| Name of an option, such as "Size", and of its values, such as "Red" | Again in every product | Once, in a **word list** for all products |

The word list saves a lot of work: a shop with 5,000 T-shirts translates "Red" once, and not 5,000 times. A new product
with the option "Colour" and the value "Red" is translated from its first day.

One word can have two meanings: "Light" is "clair" for a colour, but "léger" for a weight. So a value is always
translated together with the name of its option.

A label without a translation is shown in the main language. Labels do not differ by market or channel.

### User Story 1 - Translate attributes and categories (Priority: P1)

A staff member translates the category "Shoes", the attribute "Material" and its choices into French.

**Why this priority**: a shopper sees categories before any product, and there are few of them, so it is quickly done.

**Independent Test**: translate a category and an attribute with choices, and read both in French, German and the main language.

**Acceptance Scenarios**:

1. **Given** the category "Shoes", **When** it gets the French name "Chaussures", **Then** readers of French see it in the category tree, and readers of German, who have no translation yet, see "Shoes".
2. **Given** the attribute "Material" with the choices leather and wool, **When** the attribute and only leather are translated, **Then** a product made of both shows "Matière", "Cuir" and "Wool" in French.
3. **Given** a translation with a choice that the attribute does not have and a name that is too long, **When** it is saved, **Then** nothing is saved, and the answer names both problems.
4. **Given** a translated category, **When** its translation is taken back, **Then** the name in the main language is shown again.

---

### User Story 2 - Translate options for all products (Priority: P1)

An agent translates "Size", "Colour" and all colours once. Every product that uses these words shows them in French.

**Why this priority**: a shopper must choose a size and a colour to buy anything.

**Independent Test**: save words, and read two existing products and a new one that use them.

**Acceptance Scenarios**:

1. **Given** two products with the option "Colour" and the value "Red", **When** both words are translated once, **Then** both products show "Couleur" and "Rouge" in French, and so does a product that is created later.
2. **Given** the value "Light" in the options "Colour" and "Weight", **When** it is translated as "Clair" for "Colour" and as "Léger" for "Weight", **Then** each option shows its own word.
3. **Given** the words "Colour" and "Red", **When** a product writes them as "colour" and "RED", **Then** it is translated too.
4. **Given** a translated value "Red", **When** staff rename it to "Dark red" in one product, **Then** this product shows "Dark red" until that word is translated, and the others still show "Rouge".

---

### User Story 3 - Find what is not translated (Priority: P2)

Before the French shop opens, a staff member asks which labels have no French translation, and gives the list to an agent.

**Why this priority**: the first two stories work without it, but nobody could tell when the work is finished.

**Independent Test**: translate a part of the labels, read the list, translate what it names, and read it again.

**Acceptance Scenarios**:

1. **Given** labels of which some have a French translation, **When** a caller asks for those without one, **Then** they get exactly the others, and each option word only once, with the number of products that use it.
2. **Given** this list, **When** every label in it is translated, **Then** it is empty.
3. **Given** a word that only archived products use, an archived attribute and a removed choice, **When** a caller asks for the list, **Then** none of them is in it.

### Edge Cases

- The text in the main language is changed: for an attribute, a choice or a category, the translation stays. For an option word, it is a new word, as in story 2.
- A choice is removed or a category is deleted: its translations go away with it.
- An attribute is archived: its translations are kept, and come back with it.
- A word is translated that no product uses yet: this is allowed, so that staff can prepare a new collection.
- The last product with a word is changed: the word stays in the list, and can be taken back.
- Two values of one option get the same translation, such as "Clair" for "Light" and "Pale": this is allowed. The two values stay separate, because variants point to the value and not to its text.
- A language is removed, or the main language is changed, while labels are translated: it is refused, as in C5. The answer says how many labels are translated.
- A label is translated into the main language or into one that the shop does not have: it is refused.
- Two callers translate the same label into the same language: the second one is refused and must read it again.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: The name of an attribute, the names of its choices, and the name and description of a category MUST be able to have a translation for each language of the shop, except the main one.
- **FR-002**: The shop MUST have one word list for the names and values of options. A translation in it MUST count for all products that use the word, existing and new. Upper and lower case, and spaces around a word, MUST NOT matter.
- **FR-003**: The translation of a value MUST belong to the name of its option, so that one word can have several meanings.
- **FR-004**: A reader MUST get the translation into their language, and otherwise the text in the main language. Each label is looked up on its own.
- **FR-005**: Wherever callers can read a product, the products of a channel, attributes or categories, they MUST be able to get the labels in a language. The IDs and codes MUST stay in the answer, so that programs do not depend on a translated text.
- **FR-006**: Translations MUST follow the same limits as the text that they translate, whatever callers do at the same moment. All problems of a request MUST be named together, and either all of its changes are saved or none.
- **FR-007**: A request MUST be refused if the translations that it changes were changed since the caller read them. Changes in other languages, and of the text in the main language, MUST NOT get in its way.
- **FR-008**: Callers MUST be able to list the labels without a translation into a language, and the word list itself.
- **FR-009**: A language MUST NOT be removed, and the main one MUST NOT be changed, while labels are translated.
- **FR-010**: Translating a label MUST need the permission to change that label: the one for attributes, for categories, or to edit products for the word list. Reading MUST need the one to read products. Every change MUST appear in the change log.

### Key Entities

- **Label**: a short text around a product, such as the name of a category, an attribute, a choice, an option or an option value.
- **Word**: the name of an option, or a value together with the name of its option. All products share it.
- **Translation**: the text of a label or word in one language.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: A staff member translates an option value that 5,000 products use with one request, and all of them show it at once.
- **SC-002**: In a shop where the list of missing translations is empty, a reader of French gets no label in the main language.
- **SC-003**: While 10 callers translate labels, choices are removed, categories are deleted and languages are removed. At the end, no translation belongs to something that is gone, and no accepted change is lost.
- **SC-004**: With 100,000 products, 50,000 words and 5 languages, one product is read in a language in less than 50 milliseconds, a page of a channel in less than 200 milliseconds, and a page of the list of missing translations in less than 1 second.

## Assumptions

- **A word means the same in all products of the shop.** One product cannot translate "Red" in another way. If it must, staff give the value another name in that product.
- Labels do not differ by market or channel. For a "Sneakers" and a "Trainers" category, use the languages "en-US" and "en-GB".
- Products keep their own options, as in C1. The word list only holds translations, and does not limit which options staff can write.
- Names that only staff see are not translated: product types, markets, channels, delivery kinds and languages.
- Units, such as "kg", are not translated. They are the same in most languages.
- Text attributes of variants are not translated, as in C5.
- The names of products are in their own list (C5). The list of missing translations here is only for labels.
- Agents and people use the same requests. The platform does not translate by itself.
- Searching for a translated label belongs to the search for shoppers.
