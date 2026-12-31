# Plan: Orders in the admin

- Pages in `admin/modules/sales`, after the pattern of `catalog`: the filters are in the address of the page.
- **The payment is a part of the module `payment`** in the place `sales.order.panels`. So it can have its own permission, and shows that the places are enough.
- The buttons for today, this week and this month only fill in the days. The sum comes from `GET /v1/admin/sales/sums`.
- One new component for all modules, `Facts`, for names with their values.
- The tests buy over the API, with the test provider, as a guest does.

**Constitution**: no new dependency, nothing in the framework, permissions checked by the API.
