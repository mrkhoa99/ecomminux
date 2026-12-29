# Quickstart: Addresses for staff

1. `POST /v1/admin/promotion/promotions` with a key of staff: 200. Without a key: 401.
2. `POST /v1/promotion/promotions`: 404.
3. `GET /v1/search/products`: as before, without a key.
4. Refuse `/v1/admin` in the proxy, and buy something as a guest.
5. Make a request of staff public in the code: the test names it.
