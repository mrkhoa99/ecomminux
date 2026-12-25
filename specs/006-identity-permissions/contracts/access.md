# Contract: Identity and Permissions

The names are final when this spec is done.

## In a module

```rust
pub const EDIT: Permission = Permission::new("catalog.edit", "Create and edit products");

impl Module for Catalog {
    fn permissions(&self) -> &'static [Permission] { &[EDIT] }
    // ...
}

impl Command for RenameProduct {
    const NAME: &'static str = "catalog.rename_product";
    const ACCESS: Access = Access::Needs(&EDIT);   // or Access::Public
    // ...
}
```

A permission's name starts with the name of its module. The kernel has three: `kernel.manage_access`,
`kernel.read_audit` (added by F7), and `kernel.maintain` for the platform's own cleaning commands.

## Running a command

```rust
let caller = database.caller_of("ecomminux_4f...").await?;   // an app or agent, from its key
database.execute(&caller, &RenameProduct { .. }).await?;
database.execute_once(&caller, &RetryKey::new("7f3c-91aa")?, &RenameProduct { .. }).await?;
database.check(&caller, &EDIT).await?;                       // before reading data that is not public
```

| Caller | How to get one |
|---|---|
| App or agent | `database.caller_of(key)` |
| Staff member | `Caller::staff(id)`. Only for sign-in code (F19), the command line and tests |
| The platform itself | `Caller::system("clean_up")` |
| Visitor | `Caller::visitor(id)`. The ID is random and different for each visitor, so that two of them never share a retry key. F9 makes it |

Inside a command, `tx.caller()` gives the caller. Its `id()` is the ID of a staff member, app or agent, and its text, such
as `staff 12`, never changes. A command that a change log reader runs with `finish_with` has the system as its caller, with
the name of the reader. A retry key no longer names its caller: `execute_once` does.

## Managing access

These are normal commands. They need `kernel.manage_access`, and refuse agents.

| Command | What it does |
|---|---|
| `AddStaff`, `AddApp`, `AddAgent` | Create a caller. An agent needs a staff member and a time, 1 to 365 days |
| `AddOwner` | Create a staff member who is an owner. Only for owners and the system |
| `SwitchOff`, `SwitchOn`, `RenewAgent` | Change whether, or how long, a caller works |
| `AddRole`, `EditRole`, `RemoveRole` | Manage roles |
| `GiveRole`, `TakeRole` | Change what a caller may do |
| `CreateKey`, `CancelKey` | Manage access keys. A caller can have two usable keys |

The first owner: `ecomminux add-owner --name "Anna"`. It prints the owner's ID. It also works later, so an operator can help a shop that has lost its owner.

## Promises

1. A refused command changes nothing.
2. Removed access counts for every request that starts afterwards, on every copy.
3. An agent never has more access than its staff member.
4. Nobody can give a permission that they do not have.
5. A shop that has an active owner always keeps at least one.
6. An access key is shown once, and is not in the database or the log.

## Rules for the author

1. Only the outer command is checked, not the ones it runs with `tx.run`. Choose its permission with this in mind.
2. A permission says what a caller may do, not to which records. "Is this order yours?" is a check in the command, with `tx.caller()`.
3. Modules are trusted code. Any module can make a system caller, so review the modules that you install.
