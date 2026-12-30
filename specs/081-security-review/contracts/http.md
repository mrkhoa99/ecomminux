# Contract: HTTP

| Request | New |
|---|---|
| `PUT` and `DELETE /v1/admin/setting/settings/email.reset_link` and `email.reset_text` | Need `email.edit_reset` besides `setting.edit`. `also_needs` in the list of settings names it |
| `PUT /v1/checkout/channels/{channel}/codes` | Counts as 50 requests |
