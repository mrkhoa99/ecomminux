# Contract for modules: Customer groups

- `customer::api::group_of(db, customer)`: the group of a customer, or `None` if there is no such customer.
- `customer::api::GENERAL`: the ID of the group of new customers.
- `customer::api::GROUP`: the kind in the change log. A customer who moves is a change `group_changed` of `ACCOUNT`.
- Commands: `AddGroup`, `EditGroup`, `DeleteGroup`, `SetGroup`. Permissions: `VIEW`, `EDIT`.

Never tell a customer the name of the group.
