# Encrypt a secret

Some modules must save something that nobody may read, such as a password for another company. The framework encrypts it with a key that is only in
the environment, so a backup of the database is not enough to read it. For a password that staff enter, you need only a
[setting](add-a-setting.md).

## Set the key

```bash
ecomminux new-key    # prints a key. In your own project: cargo run -- new-key
export ECOMMINUX_ENCRYPTION_KEYS=...
```

All copies of the program need the same one. **Keep it in a safe place, but not with the backups of the database.** Without it, nobody can read the secrets
again, and staff must enter them once more. Without this variable, the shop runs, but no secret can be saved.

## Replace the key

Do it at once if somebody may have seen it.

1. Put a new key behind the old one, with a comma, and restart all copies: `old,new`. With only one copy, begin with step 2.
2. Put the new key first, and restart: `new,old`.
3. Send `POST /v1/admin/setting/secrets/encrypt-again` with `{}`, an `Idempotency-Key` and the permission `setting.edit`. Then run
   `ecomminux encrypt-phones`, or the [phones of staff](ask-for-a-code-from-the-phone.md) stop working.
4. Remove the old key, and restart.

If somebody has seen the key **and** the database, also change the passwords themselves.

## Use it in a module

```rust
let sealed = tx.encryption().encrypt("shop.token:12", &token)?; // a column of the type bytea
let token = database.encryption().decrypt("shop.token:12", &sealed)?;
```

The first text says what it is. The same one is needed to decrypt it, so an encrypted value does not work in another row. Your module also needs a way to encrypt
again: use `is_newest` to find the values with an old key.

Do not compare or search encrypted values, because the same text looks different each time. Do not use this for passwords of customers. They need a hash.
