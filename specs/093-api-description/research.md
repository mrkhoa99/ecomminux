# Research: API description

## From the Rust types

**Decision**: every type of an input or an answer needs `JsonSchema` of the library `schemars`. The functions that make an `Endpoint` ask for it, so nobody can forget it.

**Refused**: a file that people write by hand, because it is wrong after the next change. Also refused: finding the fields by running the reader of `serde` with invented values. It cannot get through types that check their value, such as a time zone, and it does not know the answers.

## It is compared with what really happens

`schemars` reads the same attributes as `serde`, but a field with its own way of writing, or a type that is described by hand, can still be wrong. So in a development build, each accepted input, each line of a file and each answer is compared with the description. Every test of an endpoint is now also a test of its description.

The comparison knows only the words of JSON Schema that `schemars` writes for our types. A complete library for it would be another dependency in every build.

## Our own rules

- A 64-bit number is text in this API. `schemars` calls it `integer` with the format `int64`, so the kernel changes these to text.
- An `Option` of an input can be left out, and in an answer it is always there. So a type that is used for both gets two names, and the one of the input ends with `Input`.
- Types get the name of their module. Without it, a new module could change the name of a type of another one.

## What strangers can read

The API never says to a stranger that an endpoint for staff exists. So the running shop gives only the public part. Everything is printed by a command, because whoever can start it has the program anyway.

## The client

**Decision**: `openapi-typescript` makes the types, and `openapi-fetch` sends the requests. Both are widely used, and the second one is small. Our own part adds what a general tool cannot know: a retry key for each change, and only where the API takes one.

- Types that can only be read (`--immutable`) do not work with `openapi-fetch`: lists lose their form. A test found it.
- An unknown field is not an error of TypeScript, because of how `openapi-fetch` finds its types. The server refuses it.
- The made files are not in the repository. They have 14,000 lines, and each shop has other modules.

## Checks

- All tests of all modules passed with the comparison, without a change of a description.
- 6 deliberate mistakes were all noticed: an input with another type, a field of an input and one of an answer that are not described, a line of a file with another type, large numbers as numbers, and a stranger who sees what staff can do.
