# Contract for modules: Settings

## `setting::api`

- `Setting::yes_no`, `Setting::number`, `Setting::text`, `Setting::word`: constants.
- `also_for(kinds)`: other values in some places. `only_for(kinds)`: only there, and none for the shop. `only_in(places)`: only in certain ones.
- `Secret::new(name, description, variable)`, with the same three.
- `add_settings(list)`: for the list in `Module::hooks`, with `declared()` of each one.
- `SETTING.get(database, places)`, and `SETTING.get_in(tx, places)` in a command.
- `SECRET.get(database, places)`: `None` if it is not set, and an error if it cannot be decrypted. `reveal()` gives the text.
- `SetSetting`, `ResetSetting`, `SetSecret`, `EncryptAgain`: the commands.

## The framework

- `Database::encryption()` and `Tx::encryption()`: `encrypt(purpose, text)`, `decrypt(purpose, bytes)`, `is_newest(bytes)`.
- `Registry::with_encryption_keys(keys)`: for tests.

## Operators

- `ECOMMINUX_ENCRYPTION_KEYS`: keys, separated by commas. The first one encrypts, and each one decrypts. A wrong one ends the start with code 2.
- `ecomminux new-key` prints a new one.
