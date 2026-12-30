# Quickstart: Own log files of modules

1. Start a shop with `ECOMMINUX_LOG_FILE=/tmp/shop/shop.log`, and a module with the two lines from the [contract](contracts/api.md).
2. The line is in `/tmp/shop/shop.own/prices-12.<this month>.log`, and not in `/tmp/shop/shop.<today>.log`.
3. Start without the variable. The line is in the error output, with `log=prices-12`.
