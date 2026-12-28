# Research: Settings

## How others keep a secret

| | Magento | MedusaJS |
|---|---|---|
| Where it is | `env.php`, or encrypted in the database if somebody enters it in the admin | Variables of the environment, which `medusa-config.ts` reads |
| What wins | The environment, then `env.php`, then the database | There is only one place |
| What staff see | Asterisks | Nothing was found about this |
| What went wrong | In 2024, the attack CosmicSting read the file with the key. Shops had to change the key and encrypt everything again | A change needs a new start |

Sources: [sensitive settings](https://developer.adobe.com/commerce/php/development/configuration/sensitive-environment-settings),
[set values](https://experienceleague.adobe.com/en/docs/commerce-operations/configuration-guide/cli/configuration-management/set-configuration-values),
[data encryption](https://developer.adobe.com/commerce/php/development/security/data-encryption/),
[CosmicSting](https://sansec.io/research/cosmicsting-hitting-major-stores),
[a provider of MedusaJS](https://docs.medusajs.com/resources/infrastructure-modules/notification/sendgrid).

**Decision**: as in Magento, staff can save a secret, which is encrypted in the database, and a value in the environment wins and locks it. The
maintainer chose this over the environment alone, because a new password then needs no restart.

**What we do better than what went wrong**: several keys can be there at once, and one request encrypts everything with the new one. The message for a
wrong key never shows it.

## Encryption

**Decision**: ChaCha20-Poly1305 from `ring`, with a random nonce for each value. The first byte is a format, then follow a mark of the key, the nonce and the
text. The name and the place are part of the check, so a value cannot be moved to another setting or channel.

**Rationale**: `ring` is there already for TLS. A few secrets that change rarely are far away from the limit of random nonces.

**Refused**: an encryption inside PostgreSQL (`pgcrypto`), because the key would then be in statements and maybe in the log of the database.

## No retry key for a secret

**Decision**: the request that saves a secret has its own address, and takes no retry key.

**Rationale**: the record of a retry key has an ordinary fingerprint of the input. Whoever has a backup could try many passwords against it. The version already
protects against a second change.

## Where it is

**Decision**: settings are the module `setting`. The framework only encrypts. The maintainer asked for this.

**Rationale**: a table with an API for staff is a feature. Every project uses the framework, but not every one needs settings.

## No copy in memory

**Decision**: each read asks the database.

**Rationale**: a change counts at once on every copy. The table is small and has an index, and settings are read once in a request or a job.
With 50,000 saved values, one read takes 0.33 ms, and 99 of 100 take less than 0.6 ms (debug build).

**Refused**: the cache of F15. It can be a second behind, and an answer of a millisecond does not need it.

## Values as text

**Decision**: one column of text, and the declaration says how to read it.

**Rationale**: the type is in the code, so the database cannot disagree with it. A value that does not fit after an update gives the next one, and not an error.

## Places

**Decision**: a place is the kind and the ID of a record, such as `catalog.channel` and 1. The module that reads a setting says which places count, from the nearest to the farthest.

**Rationale**: the module must not know what a channel is, because the catalog may use settings one day.

A setting is for the shop, for the shop and each place, only for each place, or only for certain places. The last one has IDs in the code, so it is for
the code of one project, and not for a module that others use.

**What follows**: the module cannot check that a channel exists. A value for one that does not exist is never read.
