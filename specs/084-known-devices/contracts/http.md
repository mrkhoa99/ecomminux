# HTTP Contract: Known devices

For `/v1/admin/access` and `/v1/customer`:

| Request | New |
|---|---|
| `POST /sessions` | May have `device`, the text from an earlier answer. A wrong or old one is ignored |
| Each answer with a `session` | Has `device` if the device was not known |
| `PUT /password` of staff | Has `device` also if a step is still open |

`device` is `ecomminux_staff_device_...` or `ecomminux_customer_device_...`. It is a secret, and shown only once. It allows nothing without the password.
