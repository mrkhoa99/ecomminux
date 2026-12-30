# Quickstart: Time zones for markets and channels

1. Set `"time_zone": "Asia/Tokyo"` for a channel, and order in it.
2. Read the order. `created_at_local` ends with `+09:00`.
3. Set another time zone, and read the order again. Nothing has changed.
