# Plan: The API explains itself

- **The sentence is an argument** of each function that makes an `Endpoint`, after the address. So nobody can forget it, and it is beside the address in the code. It becomes the `summary` in OpenAPI.
- **Fields** are explained by the comment of the Rust field, as before. An optional field with fixed words lost its comment on the way, which is corrected.
- **Fixed words and limits** come from attributes of `schemars`, next to the field.
- **Personal fields** get `x-personal: true` from an attribute on the field of the answer.
- **The rules are tests** in `tests/start/tests/description.rs`, because only there are all modules together.
- **New names**: `words` becomes `find` in the public search, and `since` and `until` of the audit become `from_time` and `until_time`, because they are times and not days.

**Constitution**: one path for people and agents, and no new dependency. Two exceptions:

- *Principle I, one module*: the rule belongs to the framework, but its texts are in all modules, as in F21.
- *Principle VII, deprecation before a removal*: three names of fields change at once. No version of the project has been released, so nobody uses the old ones.
