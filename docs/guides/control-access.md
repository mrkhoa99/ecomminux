# Control access

Each request has a **caller**: a staff member, an app, an AI agent, a customer, a visitor, or the platform itself. Each
command names the **permission** that it needs. The platform compares them before the command runs.

This guide is for developers. The first part shows what to write in a module, and the second how a shop gives
access.

## In a module

**1. Declare the permission** and list it in the module. This is `examples/hello/src/people.rs`:

```rust
pub const EDIT: Permission = Permission::new("people.edit", "Add and edit people");

impl Module for People {
    fn permissions(&self) -> &'static [Permission] {
        &[EDIT]
    }
    // ...
}
```

The name starts with the name of the module. The description is for the shop owner.

**2. Name it in the command:**

```rust
impl Command for AddPerson {
    const NAME: &'static str = "people.add_person";
    const ACCESS: Access = Access::Needs(&EDIT);
    // ...
}
```

A command without `ACCESS` does not compile. Use `Access::Public` only if anyone on the internet may run it,
such as adding to a cart.

**3. Check it before a read** that is not public:

```rust
database.check(&caller, &EDIT).await?;
let people = sqlx::query("SELECT ...").fetch_all(database.read()).await?;
```

## Who is calling?

| Caller | How to get one |
|---|---|
| App or agent | `database.caller_of(key).await?` |
| Staff member | `Caller::staff(id)`. Only for sign-in code, the command line and tests |
| The platform itself | `Caller::system("clean_up")`. It may do everything |
| Customer | `database.caller_of(session).await?`, see [Sign in customers](sign-in-customers.md). Never has a permission |
| Visitor | `Caller::visitor(id)`, with a random ID that is different for each visitor |

Two errors are possible:

- `NotAllowed("people.edit")`: the caller is known, but the permission is missing.
- `UnknownCaller`: the key is unknown, expired or cancelled, or the caller is switched off.

## Give access

Create the first owner on the command line. It prints the owner's ID:

```bash
docker compose up --wait postgres
export DATABASE_URL=postgres://postgres:postgres@127.0.0.1:54320/postgres
cargo run -p hello -- add-owner --name "Anna"
```

An owner can do everything. The other changes are commands, in `ecomminux_kernel::access`. This connects an agent
that works for Anna for 30 days:

```rust
let anna = Caller::staff(anna_id);
let editor = AddRole { name: "Editor".into(), permissions: vec!["people.edit".into()] };
let role = database.execute(&anna, &editor).await?;
let writer = AddAgent { name: "Writer".into(), works_for: anna_id, days: 30 };
let agent = database.execute(&anna, &writer).await?;
database.execute(&anna, &GiveRole { caller: agent, role }).await?;
let key = database.execute(&anna, &CreateKey { caller: agent, days: None }).await?;
key.reveal(); // show it once. Nobody can read it later
```

An agent needs a permission itself, and so does the staff member it works for.

**To replace a key without a break:** create the second key, put it in the app, and then cancel the first one.

**Before you give an app more access,** replace its key if somebody else may have a copy. Whoever has the key also
gets what you give the app later.

## Rules

- Only the outer command is checked, not the ones it runs with `tx.run`. Placing an order must not need the
  permission to change stock by hand. Choose the permission of the outer command with this in mind.
- A permission says what a caller may do, not to which records. "Is this order yours?" is a check in the command,
  with `tx.caller()`.
- Nobody can give a permission that they do not have, only an owner can change an owner, and an agent cannot manage
  access at all.
- Do not keep the answer of a check. Access that is taken away counts for the next request.
- Never log or save the text of a key.
- Modules are trusted code. Any module can make a system caller, so review the modules that you install.
