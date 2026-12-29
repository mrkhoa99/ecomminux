# Quickstart: Second step at staff sign-in

1. Olga is signed in. `POST /v1/admin/second_step/setups` gives a secret. She types it into her app.
2. `PUT /v1/admin/second_step/phone` with the 6 digits. The phone counts.
3. She signs in again. The answer names the step `phone_code`. With the digits, she gets a sign-in.
4. She sets `second_step.needed_for` to `everybody`. Anna signs in, and must set up a phone first.
5. Anna loses the phone. Olga removes it, and Anna sets up a new one at the next sign-in.
