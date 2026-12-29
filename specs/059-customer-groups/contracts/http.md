# HTTP Contract: Customer groups

| Request | Permission | Body or search |
|---|---|---|
| `GET /v1/admin/customer/groups` | `customer.view` | |
| `POST /v1/admin/customer/groups` | `customer.edit` | `{"code": "resellers", "name": "Resellers"}` |
| `PUT /v1/admin/customer/groups/{id}` | `customer.edit` | `{"version": "1", "name": "Other shops"}` |
| `DELETE /v1/admin/customer/groups/{id}` | `customer.edit` | `{"version": "2"}` |
| `PUT /v1/admin/customer/group-members` | `customer.edit` | `{"group": "2", "customers": ["12", "15"]}` |
| `GET /v1/admin/customer/accounts` | `customer.view` | `?email=` (the whole address) and `?group=` |

Changes need an `Idempotency-Key`. A saved group answers `{"id": "5", "version": "1"}`, and moved customers `{"changed": 2}`.

A customer in the list:

```json
{"id": "12", "email": "anna@example.com", "name": "Anna", "group": "2", "created_at": "2026-12-28T10:00:00Z"}
```

| Problem | Status |
|---|---|
| The code is taken, or a value is not valid | 422 |
| The group or a customer in `group-members` does not exist | 422, and nothing is saved |
| Another version, a group with customers, or deleting `general` | 409 |
| The group in the address does not exist | 404 |
