# Quickstart: Security review

1. With a key that has only `setting.edit`, change `email.reset_link`. The answer is 403, and names `email.edit_reset`.
2. Send `PUT /v1/checkout/channels/default/codes` 11 times at once. The last one gets 429.
3. Start a shop with `ECOMMINUX_SCHEDULE_LOG=/tmp/shop/schedule.log`. `ls -l /tmp/shop` shows `-rw-r-----`.
4. `cargo deny check advisories sources` says `advisories ok, sources ok`.
