# Quickstart: API description

1. `cargo run --bin ecomminux -- api > clients/typescript/api.json`
2. `cd clients/typescript && npm ci --ignore-scripts && npm run build`
3. `DATABASE_URL=... npm test`, with an empty database.
