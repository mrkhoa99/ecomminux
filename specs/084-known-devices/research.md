# Research: Strangers cannot block an account

## A text for each known device

**Decision**: the device keeps a secret text after a sign-in, and sends it at the next one. Each known device has its own count of failures, and everybody else shares one.

**Rationale**: a stranger does not have the text, so they can only block each other. OWASP describes the same idea as "device cookies".

**Refused**:

- *A count for each network address*: an attacker has many, a school has one, and addresses are personal data.
- *Longer and longer pauses*: the stranger causes them, and the customer waits.
- *A picture puzzle*: it needs another company, and stops people more than programs.

## 5 devices

**Decision**: the last 5 used, for a year.

**Rationale**: each one has 10 tries of its own. Nobody gets a device without the password or the mailbox, so this helps only a thief of the text.

## A new password makes the device known at once

**Decision**: `PUT /password` gives the text also if a second step is still open.

**Rationale**: a stranger who goes on would block the login again before the step is done.

## The time of an answer

**Found**: for customers, only an address with an account had something to save. With a slow disk, the answer took 52 ms and not 23, so a stranger could find out who has an account. It also made the test
`an_unknown_address_takes_as_long` fail now and then on GitHub.

**Decision**: a wrong answer is counted without waiting for the disk (`synchronous_commit = off`, only for this transaction), and an unknown address goes the same way. Measured with a database whose commits wait 25 ms:

| | With an account | Without |
|---|---|---|
| Before | 52 ms and 51 ms | 23 ms and 22 ms |
| After | 18.6 ms and 18.2 ms | 17.8 ms and 17.7 ms |

**The price**: if the server of the database stops, wrong answers of the last second can be forgotten.

**Not changed**: after 10 wrong passwords, only an address with an account is blocked, and registering says that an address is taken. So it is still possible to find out, but each try costs more.

## Checks

10 deliberate mistakes in the two modules were all noticed: the device of somebody else (2), steps that count for strangers, no limit of devices, a sign-in that forgets the tries of strangers (2), devices that stay after
a new password (2), a device that is known only after the step, and a block that is not checked again.
