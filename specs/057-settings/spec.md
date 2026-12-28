# Feature Specification: Settings

**Feature Branch**: `057-settings`

**Created**: 2026-12-28

**Status**: Written without separate approval. The maintainer asked for this

**Map code**: F13. **Needs**: F3 (commands), F6 (identity and permissions)

**Input**: User description: "A module declares a setting with a type and default, and staff can change it." The maintainer added: look at how Magento and MedusaJS
handle sensitive values; save them encrypted in the database, and let the environment win, as in Magento; settings are a module, and the framework only encrypts.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Change how the shop works (Priority: P1)

A module needs the address from which the shop sends emails. Its developer declares a setting. Staff see it with its description, and change it without a developer and without a restart.

**Why this priority**: it is what the spec is for. The emails of F22 need it first.

**Independent Test**: a sample module with settings of every type. Read them, change them, and use them on two copies of the program.

**Acceptance Scenarios**:

1. **Given** a setting that nobody has changed, **When** a module reads it, **Then** it gets the default.
2. **Given** a setting, **When** staff change it, **Then** every copy of the program uses the new value for work that starts afterwards.
3. **Given** a value of the wrong type, or one that the module refuses, **When** staff save it, **Then** it is refused with the reason, and the old value stays.
4. **Given** two people who edit the same setting, **When** the second one saves, **Then** they are told that somebody else was first.
5. **Given** a changed setting, **When** staff reset it, **Then** the default counts again.

---

### User Story 2 - Another value for one place (Priority: P2)

A shop has a French and a Japanese website. Each one sends emails from its own address.

**Why this priority**: a shop with one website does not need it.

**Independent Test**: set values for the shop, a market and a channel, and read them for several channels.

**Acceptance Scenarios**:

1. **Given** a value for the shop and another one for a channel, **When** a module reads it for this channel, **Then** it gets the one of the
   channel. All other channels get the one of the shop.
2. **Given** a setting that the module allows only for the whole shop, **When** staff set it for a channel, **Then** it is refused.
3. **Given** a setting only for channels, such as a logo, **When** staff set it for the whole shop, **Then** it is refused. A channel without a
   value has the default.
4. **Given** a setting only for one channel, **When** staff set it for another one, **Then** it is refused.
5. **Given** two channels with their own mail accounts, **When** staff save a password for each one, **Then** each channel uses its own.

---

### User Story 3 - Save a password that nobody can read (Priority: P1)

The mail server needs a password. Staff enter it, and it works at once. It is encrypted in the database, and nobody can read it again. An
operator who prefers the environment puts it there, and then staff cannot change it.

**Why this priority**: a readable password in the database is in every backup.

**Independent Test**: save a secret and use it. Search the database, the log and all answers for it. Then replace the key.

**Acceptance Scenarios**:

1. **Given** a secret, **When** staff save it, **Then** modules can use it at once, and the list says only that it is set.
2. **Given** a secret in the environment, **When** a module reads it, **Then** it gets this one, and staff cannot save another one.
3. **Given** a program without a key, **When** staff save a secret, **Then** they are told what the operator must set.
4. **Given** a new key in front of the old one, **When** staff start the new encryption, **Then** all secrets work without the old key.
5. **Given** a secret whose key is gone, **When** a module reads it, **Then** it gets an error, and not "no password".

### Edge Cases

- A module is removed: its values stay, and are there again when it comes back.
- A new version of a module changes the type: the saved value does not fit, so the default counts, and the log names the setting.
- A new version of a module allows fewer places: the values of the others do not count any more, and staff can remove them.
- A variable that is empty is the same as none.
- An encrypted value is moved to another setting or channel: it cannot be decrypted there.
- The password of a channel cannot be decrypted: this is an error. The one of the shop could be for another account.
- A key that is not valid: the program does not start, and the message does not show the key.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: A module MUST be able to declare settings with a name, a description, a type, a default, and its own check.
- **FR-002**: The types MUST be yes or no, a whole number, a text, and one of several words.
- **FR-003**: Staff with a permission MUST be able to see all settings, with the type, the default and the values.
- **FR-004**: Staff with another permission MUST be able to change and reset a value. The change log and the audit record MUST have the ID
  of the changed value, but never the value itself.
- **FR-005**: A change MUST count for everything that starts afterwards, on every running copy.
- **FR-006**: A module MUST be able to allow other values for some kinds of places, such as channels, also for a secret. It
  MUST also be able to declare a setting only for such places, or only for certain ones. The value of the nearest place MUST count.
- **FR-007**: An edit of an old version MUST be refused.
- **FR-008**: A secret MUST be saved only encrypted, with a key that only the environment has. A value in the environment MUST win. The platform
  MUST NOT show a secret, write it to the log, or keep a fingerprint of it.
- **FR-009**: A mistake in a declaration MUST be an error of the compiler, or else an error that names the setting.
- **FR-010**: A saved value that does not fit any more MUST NOT break a request. The default counts.
- **FR-011**: The framework MUST offer the encryption to every module. A key MUST be replaceable without entering the secrets again.

### Key Entities

- **Setting**: declared by a module, such as `email.sender`.
- **Value**: what staff have chosen, for the shop or for one place.
- **Secret**: a setting that nobody can read, such as a password.
- **Key**: encrypts secrets. Only the environment has it.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: After a change on one copy, no read that starts afterwards on another copy gets the old value, in 1,000 attempts.
- **SC-002**: After all kinds of requests, no secret is found in a table, an answer or the log.
- **SC-003**: Reading a setting takes less than 1 millisecond.

## Assumptions

- **Whoever can change settings can also find out secrets**, for example by sending the password of the mail server to their own server. So this
  permission is only for people whom the merchant trusts with the whole shop.
- The module does not know what a channel is. A module says which places are asked, from the nearest to the farthest.
- A value in the environment counts for the whole shop and all channels that have the setting. Different ones for each channel are saved in the database.
- The page in the admin comes later. The API has what it needs.
- Settings that are needed before the database, such as its address, stay flags and variables of the program.
