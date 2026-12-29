# Quickstart: Staff sign-in

1. `cargo run -p hello -- add-owner --name "Olga" --email olga@example.com` prints an ID and a code.
2. `PUT /v1/admin/access/password` with the code and a password: Olga is signed in.
3. `POST /v1/admin/access/roles` with `{"name": "Marketing", "permissions": ["promotion.view", "promotion.edit"]}`.
4. `POST /v1/admin/access/staff` with `{"name": "Anna", "email": "anna@example.com", "roles": ["2"]}`. Anna gets an email.
5. Anna chooses a password. She can change a coupon code. A new price is refused with 403.
6. Olga switches Anna off. Anna's next request is refused with 401.
