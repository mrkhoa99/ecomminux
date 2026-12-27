# Research: Replaceable services

## 1. What a service is

- **Decision**: a constant that the owner exports in its `api.rs`, as for a hook place. It has a name, a description, and a Rust trait as its type. The compiler refuses a replacement that does not fit.
- The owner lists it in `Module::services` together with its own implementation. Other modules list theirs in `Module::replacements`. Both are created once, when the registry is made.
- **Not chosen**: choosing an implementation by its type while the program runs, as Magento does with preferences. It works for every class, so nobody can say what is safe to replace.
- **Not chosen**: a hook that gives back a whole new value. The owner would still calculate its own, and could not be a call to another company.

## 2. The last one does not win

- **Decision**: two replacements stop the start. The constitution (VII) demands it.
- **Not chosen**: the order of the modules decides, as for hooks. With hooks, all of them run, and the order only changes the result. With replacements, one would silently do nothing.
- All modules are named in the message, not only the first two.

## 3. The owner always has an implementation

- **Decision**: a service cannot be offered without one. Every project then starts with only the core modules, and nobody has to handle "there is none".

## 4. How to get it

- **Decision**: `TAX.get(tx.services())?` and `TAX.get(database.services())?`, like the adjustments of hooks. It gives an `Arc`, so that a command can use its connection at the same time.
- A service that is not listed is an internal error when it is used, like a hook place.

## 5. Mistakes in a replacement

- The platform hands over the implementation and does not stand between it and the caller. It cannot catch an error there or say which module made it.
- **Decision**: the start writes each replaced service to the log, and `ecomminux services` shows it. Errors are handled as everywhere: a panic ends one request, not the program.
- **Not chosen**: a wrapper around each call. It would need code for each trait.

## 6. A service that ends

- **Decision**: the owner adds the new one, and marks the old one with `replaced_by`, as for places. `OLD.replacement(services)` says whether somebody still replaces the old one, so the owner can go on using it until the next major version.

## 7. Results

- **SC-001**: all 24 orders of four modules, also when one needs another. What answered was always the same as the list.
- **SC-002**: getting a service takes 0.00003 ms, and 0.00007 ms in 99 of 100 cases, in a release build on a MacBook.
- **SC-003**: the module in `examples/hello/src/casual_greeting.rs` has 22 lines of code without its test, and adding it to a project needs 2 more.
