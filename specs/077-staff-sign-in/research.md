# Research: Staff sign-in, and managing staff and roles

## Where sign-ins are kept

**Decision**: a table in `access`, with the fingerprint of the text. The framework asks the module with each request, as for keys.

**Rationale**: signing out and switching off then count at once on every copy. The check is one query that is made already.

**Refused**: a signed token that needs no query. It cannot be taken back.

## One text for all callers

**Decision**: the text of a staff sign-in starts differently from that of a customer and from a key. All three are sent as `Authorization: Bearer`.

**Rationale**: the framework knows from the start whom to ask. A customer's text can never become a staff member.

**Refused**: cookies. Then another website could send requests in the name of a staff member.

## Signing in below `/v1/admin`

**Decision**: an endpoint without a permission can say that it is for staff. Then it is below `/v1/admin`. The other direction does not exist.

**Rationale**: C18 lets the permission decide, and signing in has none. A module can only close more with this, never open something. The request stays in the list of public requests, because anybody who gets through the proxy can send it.

## Taking over an account

**Decision**: changing an address, sending an invitation and making a code count as giving everything that the person has. So the caller must have all of these permissions, and only an owner can do it for an owner.

**Rationale**: whoever controls the address can choose a new password. Without the rule, a manager of the marketing staff could become the owner.

**Also**: a new address ends all codes of the old one.

## What a module can add

**Decision**: three named places, in the same way as a payment provider is added.

| Place | What a module does there | Example |
|---|---|---|
| `access.sign_in_steps` | Adds a step with a name. It says for whom it is needed, and checks the answer | A code from a phone, a hardware key |
| `access.before_sign_in` | Refuses a sign-in after the password, with the network address and the staff member | Only from the office, not at night |
| `access.before_password` | Refuses a new password | Not one of the last five, not in a list of stolen ones |

After the password, the platform asks every step whether it is needed for this person. If one is, the answer has its name and a text that is only good for finishing this sign-in, for 5 minutes. Wrong answers count together with wrong passwords, 10 in 15 minutes. With an own count for each try, somebody who
knows the password could begin again and again, and guess for ever. The sign-in itself is made after the last step.

**Rationale**: a module can only make the sign-in harder. It never sees the password, except at `access.before_password`, and has no way to say "let them in".

**Refused**: a service that replaces the whole sign-in. Each such module would have to get the blocking, the equal answers and the ending of sign-ins right again. Signing in with the account of another company, such as Google, needs more than these places, and its own spec.

## The way of the emails

**Found while building**: the codes for passwords go through the mail server, and the link and the words are settings. So everybody with `setting.edit` could have
sent the code of an owner to themselves, and become an owner.

**Decision**: a setting can ask for another permission besides `setting.edit`. The mail server, its user and password, and all settings for the emails of staff ask for
`email.edit_server`. Nobody can give a permission that they do not have, so only owners have it at first.

**Refused**: only a note in the guide. A role such as "Shop settings" looks harmless.

## The first owner

**Decision**: `add-owner` prints a code. `staff-code` prints a new one for a staff member who exists. Both are typed into `PUT /v1/admin/access/password`.

**Rationale**: email needs settings, and settings need an owner. Whoever can run the command can already read the database.

**Refused**: a password on the command line. It would stay in the history of the terminal.

## How long

| What | How long | Why |
|---|---|---|
| Sign-in | 12 hours | A working day. A lost laptop is useless the next morning |
| Invitation | 3 days | Somebody added on Friday can use it on Monday |
| Code for a new password | 1 hour | As for customers |

## Passwords

**Decision**: Argon2id as for customers, but 12 characters or more. The code moves to the framework, because a second module needs it. Staff have their own limit for checks at the same time.

**Rationale**: with one shared limit, many sign-ins of strangers in the shop would keep staff out.

## Left out

- A second step at sign-in. It is F30.
- Requests for apps, agents and keys. The answer with a key needs its own rules for the website of staff.

## Results

- **SC-001**: a test adds a staff member with requests alone. She adds a promotion with a coupon code, and is refused for markets and staff.
- **SC-002**: 6 rounds with 6 sign-ins at the same time as a new password. No old sign-in works afterwards.
- **SC-003**: no password, sign-in, answer or code in any table or in the log at its lowest level, also when sending has failed.
- **SC-004**: recognising a staff member takes **0.96 ms**, with 100,000 sign-ins in the table, on a laptop with a database that has 1 processor. This meets the goal of
  1 ms, but only just. A whole request takes 1.89 ms, and 1.90 ms for an app, so it is as fast as an access key. Most of it is the way to the database: finding the text,
  and then a small transaction for the check. A sign-in takes 18 ms, because of the password.
- **SC-005**: the module with a step in the tests has about 35 lines.
- **Deliberate breaks**: 28 mistakes were put into the code, one at a time. The tests noticed all of them in the end. For one, a test was missing: that a sign-in counts
  only for its own staff member.
- **After 10 wrong passwords, the answer "blocked" shows that the address exists.** It is the same for customers. Without it, staff would not know why the right password
  does not work.
