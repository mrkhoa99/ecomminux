# Contract: What a Module Writes

The names are final when this spec is done.

```rust
impl Module for People {
    fn endpoints(&self) -> Vec<Endpoint> {
        vec![
            Endpoint::command::<AddPerson>(Method::Post, "/people"),
            Endpoint::command::<RenamePerson>(Method::Patch, "/people/{id}"),
            Endpoint::list("/people", Access::Needs(&VIEW), list_people),
        ]
    }
    // ...
}
```

The address is below the version and the name of the module: `/v1/admin/people/people/{id}`.

| Function | Use |
|---|---|
| `Endpoint::command::<C>(method, address)` | A change. The permission is `C::ACCESS` |
| `Endpoint::command_without_retry_key::<C>(method, address, reason)` | A change whose answer must not be saved, such as a new access key |
| `Endpoint::read(address, access, function)` | One record |
| `Endpoint::list(address, access, function)` | Records in pages |

| Added to an endpoint | Meaning |
|---|---|
| `.since(2)` | New in version 2 of the API. Without it, version 1 |
| `.until(1, "2027-06-01")` | Not in version 2 and later. Old clients get a notice, with the date of the replacement |

## Input

- A command needs `Deserialize` and `Serialize`, and its output too.
- `{id}` in the address fills the field `id`. The body has the other fields. A read takes them from the address and the part after `?`.
- A field that may be missing is an `Option`. All others are required.
- `#[serde(default)]`, `#[serde(flatten)]`, untagged enums and enums with data are not supported in input.

## A read

```rust
#[derive(Deserialize)]
struct ListPeople { name: Option<String> }

async fn list_people(read: Read<ListPeople>, page: PageRequest) -> Result<Page<Person>, CommandError>
```

`read.database.read()` gives the read-only connections, and `read.caller` the caller. The permission has already been
checked.

| For a list | Meaning |
|---|---|
| `page.after::<i64>()?` | The place that the function gave with the page before, or `None` |
| `page.one_more()` | How many records to read. The extra one shows that there are more |
| `Page::new(items, &page, place)` | Makes the page. `place` gives the place of a record, such as its ID |

## Promises

1. An endpoint cannot be public by mistake: a command has `ACCESS`, and a read does not compile without it.
2. Every endpoint is checked before the storage changes. A mistake ends the start with code 2.
3. A module never sees an access key or the text of a visitor.

## Rules for the author

1. To break clients, add a new endpoint with `.since(2)` and keep the old one with `.until(1, ...)`. Do not edit the old one.
2. "Is this order yours?" is a check in the command or read, with the caller.
3. A list needs an order that never changes for a record, such as its ID.
