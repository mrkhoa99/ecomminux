# Research: Security review

The code was read, not only searched. For each finding, a test was written first, and it failed.

## Findings

| | Finding | How bad | What happens |
|---|---|---|---|
| 1 | With `setting.edit`, somebody could change the link in the email for a new password, and take over accounts of customers. A guide warned of it | High | Fixed |
| 2 | Coupon codes could be guessed, 30,000 in a minute from one address. Specs 036 and 043 had asked for a limit | Medium | Fixed |
| 3 | Copies of logs, uploads, and the log of the scheduled jobs could be read by every user of the server | Medium | Fixed |
| 4 | Nobody would have noticed a known hole in a library. There is none now | Medium | Fixed |
| 5 | Whoever knows an address can keep its account blocked, with 10 wrong passwords every 15 minutes | Medium | On the map, F34 |
| 6 | The log of the scheduled jobs grows for ever, and copies of logs stay for ever. They can have private data | Low | On the map, F35 |
| 7 | The program takes a connection to the database without encryption, and no guide said how to ask for more | Medium | In the guide |
| 8 | A blocked sign-in leaves nothing in the log or the audit record, so nobody sees an attack on staff | Medium | On the map, F36 |
| 9 | The account of a customer cannot be deleted, and its data cannot be exported | Medium | On the map, U5 |
| 10 | No guide asked for the header that makes browsers use only encryption | Low | In the guide |

Findings 7 to 10 come from a second look, with the list of the
[security auditor](https://github.com/addyosmani/agent-skills/blob/main/agents/security-auditor.md) of `agent-skills` and the OWASP Top 10 of 2025.

## A permission of its own for the link

**Decision**: `email.edit_reset`, and not `email.edit_server`.

**Rationale**: `email.edit_server` is as strong as being an owner. A person who only writes texts for customers should not need that.

**The text needs it too**: with `https://other.example/?{link}`, the code would go to another server.

## 50 requests for coupon codes

**Decision**: the same cost as for a password, where the codes are entered. The answer comes later, from reading the totals, and stays cheap.

**Refused**: a counter for each cart. A stranger can have as many carts as they want.

## Rights of files

**Decision**: `0640` for every new file in a folder, also for public ones, because the shop gives out all files itself.

**Known**: a backup program with another user must be in the group now.

## Checking libraries

**Decision**: `cargo deny` in a workflow of its own, for each pull request and once a day. The action is named by its commit.

**Known**: nobody works on `humantime` any more (RUSTSEC-2026-0542). That is no hole. It only reads and writes times, so it stays, with the reason in `deny.toml`.

## What was read

- **Getting in**: sign-in, new passwords, sessions, keys and the second step, of customers and staff.
- **More permissions**: how every command and read checks its permission, managing staff and roles, settings, saved imports, and the work of staff that goes on later.
- **Data of others**: orders, invoices, parcels, downloads, carts, addresses and private files. All of them compare the owner in one place, and answer the same for "not yours" and "not there".
- **Input from strangers**: SQL, uploads, images, addresses to fetch from, payment notices, the limits, and kept answers.
- **Secrets**: encryption, logs, error reports, the audit record, the image for Docker and CI.

## Looked at, and stays

- **A registration says that an address is taken, and "blocked" shows that it exists.** Decided in specs 056 and 077.
- **A sign-in of a customer lasts 90 days.** Decided in spec 056. A new password ends all of them.
- **An address is not checked when somebody registers.** Nothing trusts it: an order belongs to whoever placed it, never to an email address.
- **The test provider for payments is always there.** Only staff with `payment.edit` can offer it, and a guide warns of it.
- **The server waits for slow connections.** The guide says that the proxy must close them.
- **The token of a payment is in the database until there is a result.** Only the payment company can use it.
