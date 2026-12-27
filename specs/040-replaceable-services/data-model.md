# Data Model: Replaceable services

No tables.

| Type | Purpose |
|---|---|
| `Service<T>` | A named service. `T` is a trait, such as `dyn Tax` |
| `Offer` | A service with the implementation of its owner, for `Module::services` |
| `Replacement` | Another implementation, for `Module::replacements` |
| `Services` | All services of a project, each with the implementation that is used |

## Rules, checked at the start

- The name of a service is `<module>.<name>`, with the same letters as a permission. The description is not empty.
- A module does not list the same service twice.
- `replaced_by` names another service of the same module.
- The service of each replacement is in the project, with the same trait.
- Each service has at most one replacement.

A mistake ends the start with code 2, before any storage changes.
