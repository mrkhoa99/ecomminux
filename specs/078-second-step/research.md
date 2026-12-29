# Research: Second step at staff sign-in

## Which codes

**Decision**: time-based codes (RFC 6238) with SHA-1, 6 digits and 30 seconds. The code of the moment, the one before and the one after count.

**Rationale**: every app can do exactly this. Several popular apps ignore other settings without a word, and would then show wrong codes. The known weakness of SHA-1 does
not matter here, because nobody can choose what is signed. `ring` is used already, and has it.

**Refused**: SMS and email. A phone number can be taken over, and whoever reads the mailbox can already choose a new password.

## Each code once

**Decision**: the number of the last used 30 seconds is saved with the phone, in the same transaction that says "right". Only a later one counts.

## Setting it up during a sign-in

**Decision**: the step has one name, `phone_code`. The website sends the text of the open step to `POST /v1/admin/second_step/setups`. Somebody without a phone gets the
secret, and answers the step with the first code. Somebody who has a phone gets 409, and the website asks for the code.

**Rationale**: whoever has the text has just entered the right password. For this, `access` tells other modules who an open step belongs to. Every developer can use it.

**Refused**: a sign-in that may do nothing except setting up a phone. Each request would have to know about it, and one mistake would open everything.

## Who may help

**Decision**: the rule of F19 for "may act as this person", as a function that other modules can call. Removing a phone is half of taking over an account.

## Who decides

**Decision**: two settings that need the permission `second_step.manage` besides `setting.edit`: `second_step.needed_for` with `nobody`, `free`, `roles` or `everybody`,
and `second_step.roles` with the IDs of roles.

**Rationale**: names of roles can change, and then nobody would need the step any more, without anybody noticing.

## The secret of a phone

**Decision**: encrypted with the keys of the platform, for the purpose "this staff member". Spare codes are random, so a fingerprint is enough.

**Rationale**: a copied backup then gives nobody a code. The secret must be readable for the platform, because it calculates the same code.

## A shop that locks itself out

**Decision**: the operator removes the phone of an owner at the command line. The owner then sets up a new one while signing in.

**Refused**: a command that switches the step off. If the key for encryption is missing, the operator can set one, because the same person starts the program.

## A new key for encryption

**Decision**: the operator encrypts all phones again with the command `encrypt-phones`, before the old key goes. Without it, all phones would stop working.

## Results

- **SC-001**: a test tries all 4 values with a person who has a phone, one with a listed role and one without.
- **SC-002**: of 10 sign-ins with the same code at once, exactly one got in. The same is true for a spare code. Another test makes two of them meet for certain.
- **SC-003**: no secret of a phone and no spare code in any table or in the log at its lowest level.
- **SC-004**: the codes are those of the examples in RFC 6238 and RFC 4226.
- **SC-005**: the tests of `access` run without this module, and pass.
- **Deliberate breaks**: 23 mistakes were put into the code, one at a time. The tests noticed all of them in the end. For two, tests were missing: two checks of a code
  that wait for each other, and a setup at the step of another module.
- All 1,237 tests passed.
