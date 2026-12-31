# Research: Find orders and their sums

- With 1,000,000 orders in one year, measured with a program that is not optimized:

| Question | Time |
|---|---|
| The newest orders | 108 ms (the first request) |
| Orders of a month | 128 ms |
| Orders of a month that wait | 70 ms |
| An email address | 5 ms |
| Sums of November | 44 ms |
| Sums of November for each day | 192 ms |
| Sums of November for each week and product | 372 ms |

- The measurement stays in the tests: `cargo test -p sales --test find -- --ignored --nocapture`.
- **No table with prepared sums.** They would have to follow each cancelled order, and the time is good enough without.
