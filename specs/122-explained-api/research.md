# Research: The API explains itself

## Before and after, for a shop with all modules

| | Before | After |
|---|---|---|
| Requests that say what they do | 2 of 239 | all |
| Fields after the `?` of an address without an explanation | 89 of 186 | 0 |
| Names for a text that somebody looks for | `find` and `words` | `find` |

## The sentence is an argument

**Decision**: each function that makes an endpoint asks for it, so a new endpoint without it does not compile.

**Refused**: the comment of the command. Many comments are for developers, such as "Changes only what is given", and a read has no type of its own to comment. Also refused: a method such as `.about("...")`, because it can be forgotten.

## No language for filters

**Decision**: a few fixed names, and fixed words in them, such as `by=week,product`.

**Refused**: free filters such as `filter[total][gt]=100`. Every combination would need an index, and who reads the description does not see which ones work.

## A lost comment

An optional field with fixed words, such as `state`, has the form "this type or `null`". When `null` was taken out for an address, the comment of the field went with it. So `state` was explained in the code of some lists, and never in the description. A test found it.

## Personal fields

- The mark is on the field and not on the type, because a `name` can be that of a person or of a product.
- `false` says that somebody has looked. It is used for free JSON, and for the name of a shipping method beside a postcode.
- The test knows names such as `email` and `street`. **It cannot find a personal field with an unusual name**, or a person in a free text. Whoever gives answers to an AI model must know this.
- The export of a customer is marked as a whole.

## Checks

- 11 deliberate mistakes were tried. 10 were noticed by the rules, and the compiler stopped one.
- All Rust tests ran together: 1348 passed and 2 failed, both in `framework/kernel/tests/change.rs`, which this change does not touch. One compares the clock of the computer with that of the database, and the other could not reach the database for a moment. The computer had gone to sleep several times that evening, which is the probable reason. Alone, that file passed three times in a row.
- The client (5 tests), the agents (11), the admin (66 and 143 in the browser) and the first order (1) passed.
- The 12 browser tests of the agents passed with the sound output of Chrome turned off. With it, the two tests that speak failed on this computer: the clock of the sound in Chrome stood still, also on an empty page without our code.
