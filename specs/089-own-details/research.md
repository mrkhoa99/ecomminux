# Research: Customers change their own details

## The link needs the session, too

**Decision**: the customer must be signed in when the code is sent back.

**Rationale**: after a typing mistake, a stranger gets the link. If the link alone was enough, the address of the stranger would be in the account, and the stranger could then ask for a new
password.

**Cost**: somebody who opens the link on another device has to sign in there first.

## The warning comes before the change

**Decision**: the old address gets the warning when somebody asks, not after the change.

**Rationale**: the customer can still stop it, because a new password closes open changes.

The row keeps the old address, so the warning is right also if the job runs late. The jobs have only the number of the row.

## A new session after a new password

**Decision**: the answer is the same as after a reset: a new session and a new device. Everything old ends.

**Refused**: keeping the session of the request. A thief could have the same one.

## No special permission for the new settings

**Decision**: `setting.edit` is enough for `email.confirm_link` and the texts. The code alone opens nothing, because it needs the session of the customer.

## No retry key where a password is sent

**Decision**: these two requests take no `Idempotency-Key`. With one, a fast fingerprint of the password would be saved.

## Checks

6 deliberate mistakes were all noticed: the link works for another customer, there is no warning, a new password does not stop a change, other sessions stay, an old code for a password
still works, and a link goes to an address that somebody has.
