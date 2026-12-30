# Quickstart: Customers change their own details

1. Set up emails with Mailpit, and set `email.confirm_link`.
2. Register, and ask for another address. Mailpit has two emails.
3. Send the code of the link with the session. `GET /v1/customer/me` has the new address.
