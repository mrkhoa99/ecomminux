# Contract

| What | Result |
|---|---|
| `ecomminux api` | The whole description on the standard output |
| `ecomminux api --public` | Without everything below `/v1/admin` |
| `GET /v1/kernel/description` | The same as `--public`, for everybody |

## Names

- A function: the method and the address without the version, such as `get_admin_sales_orders_order`.
- A type: the module and the name in Rust, such as `SalesOrder`. With `Input` at the end if it is sent.

A type of another module inside an answer has the name of the module that answers. So a change in one module never renames something of another one.
