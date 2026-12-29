# Quickstart: Log file

1. `ECOMMINUX_LOG_FILE=/tmp/shop/shop.log ecomminux run`
2. `tail -f /tmp/shop/shop.*.log` shows the same lines as the error output.
3. Add a file `shop.2020-01-01.log`, and start again. It stays.
4. Start with `ECOMMINUX_LOG_BACKUP=/tmp/backup`. Now it is there, compressed, and not in the first folder any more.
