//! The addresses of a customer.

use catalog::api::is_country;
use ecomminux_kernel::access::Access;
use ecomminux_kernel::command::{Command, CommandError, Problems, Tx, Version};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::api::ADDRESS;
use crate::store::{self, SavedAddress};

const MOST_ADDRESSES: usize = 50;
// As in an order, so that a saved address always fits there.
const LONGEST_TEXT: usize = 200;
const LONGEST_PHONE: usize = 50;
const LONGEST_POSTCODE: usize = 12;

/// The fields have the names that they have in an order.

// Not `Debug`, because it is about a person.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, sqlx::FromRow, JsonSchema)]
pub(crate) struct Address {
    #[schemars(extend("x-personal" = true))]
    pub(crate) name: String,
    #[schemars(extend("x-personal" = true))]
    pub(crate) company: Option<String>,
    #[schemars(extend("x-personal" = true))]
    pub(crate) street: String,
    #[schemars(extend("x-personal" = true))]
    pub(crate) city: String,
    #[schemars(extend("x-personal" = true))]
    pub(crate) region: Option<String>,
    /// Up to 12 letters and digits, with spaces and hyphens. Not every country has them.
    #[schemars(extend("x-personal" = true))]
    pub(crate) postcode: Option<String>,
    /// Such as `FR`.
    pub(crate) country: String,
    #[schemars(extend("x-personal" = true))]
    pub(crate) phone: Option<String>,
}

/// Adds an address of the customer who is signed in.
#[derive(Clone, Serialize, Deserialize, JsonSchema)]
pub(crate) struct AddAddress {
    address: Address,
    /// The first one always is.
    usual: Option<bool>,
}

/// Replaces an address. A field that is missing is taken away.
#[derive(Clone, Serialize, Deserialize, JsonSchema)]
pub(crate) struct EditAddress {
    id: i64,
    /// The version that the caller read.
    version: Version,
    address: Address,
    /// `true` makes it the usual one. To take this away, choose another one.
    usual: Option<bool>,
}

#[derive(Clone, Copy, Serialize, Deserialize, JsonSchema)]
pub(crate) struct DeleteAddress {
    id: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub(crate) struct ChangedAddress {
    id: i64,
    /// Send it with the next change.
    version: Version,
}

/// Can the checkout use it? Spaces and hyphens do not count there.
fn is_postcode(text: &str) -> bool {
    let mut kept = text.chars().filter(|c| !matches!(c, ' ' | '-'));
    let count = kept.clone().count();
    (1..=LONGEST_POSTCODE).contains(&count) && kept.all(|c| c.is_ascii_alphanumeric())
}

impl Address {
    /// As it is saved.
    fn check(&self) -> Result<Self, CommandError> {
        let mut problems = Problems::default();
        let mut read = |field: &str, text: Option<&String>, longest: usize| {
            let text = text.map_or("", |text| text.trim());
            let is_valid = text.chars().count() <= longest && !text.contains(char::is_control);
            let message = format!("Enter up to {longest} characters");
            problems.check(is_valid, &format!("address.{field}"), "invalid", &message);
            Some(text.to_owned()).filter(|text| !text.is_empty())
        };
        let name = read("name", Some(&self.name), LONGEST_TEXT);
        let company = read("company", self.company.as_ref(), LONGEST_TEXT);
        let street = read("street", Some(&self.street), LONGEST_TEXT);
        let city = read("city", Some(&self.city), LONGEST_TEXT);
        let region = read("region", self.region.as_ref(), LONGEST_TEXT);
        let postcode = read("postcode", self.postcode.as_ref(), LONGEST_TEXT);
        let phone = read("phone", self.phone.as_ref(), LONGEST_PHONE);
        for (field, text) in [("name", &name), ("street", &street), ("city", &city)] {
            let field = format!("address.{field}");
            problems.check(text.is_some(), &field, "required", "Enter something");
        }
        let is_valid = postcode.as_deref().is_none_or(is_postcode);
        let message = "Enter up to 12 letters and digits";
        problems.check(is_valid, "address.postcode", "invalid", message);
        let message = "Enter a country code with two letters, such as FR or GB";
        let is_known = is_country(&self.country);
        problems.check(is_known, "address.country", "unknown", message);
        problems.into_result()?;
        Ok(Self {
            name: name.unwrap_or_default(),
            company,
            street: street.unwrap_or_default(),
            city: city.unwrap_or_default(),
            region,
            postcode,
            country: self.country.clone(),
            phone,
        })
    }
}

/// Locks the addresses of whoever is signed in.
async fn own(tx: &mut Tx) -> Result<(i64, Vec<SavedAddress>), CommandError> {
    let customer = tx.caller().customer_id();
    let customer = customer.ok_or(CommandError::UnknownCaller)?;
    let all = store::lock_addresses(tx.db(), customer).await?;
    Ok((customer, all))
}

/// The usual one until now is an address like the others.
async fn make_room(tx: &mut Tx, all: &[SavedAddress]) -> Result<(), CommandError> {
    if let Some(old) = all.iter().find(|one| one.usual) {
        store::set_usual(tx.db(), old.id, false).await?;
        tx.record(ADDRESS, old.id, "edited");
    }
    Ok(())
}

impl Command for AddAddress {
    const NAME: &'static str = "customer.add_address";
    const ACCESS: Access = Access::Public;
    type Output = ChangedAddress;

    async fn run(&self, tx: &mut Tx) -> Result<ChangedAddress, CommandError> {
        let (customer, all) = own(tx).await?;
        let address = self.address.check()?;
        if all.len() >= MOST_ADDRESSES {
            let mut problems = Problems::default();
            let message = "You can save at most 50 addresses";
            problems.add("address", "too_many", message);
            return Err(CommandError::Invalid(problems));
        }
        let usual = all.is_empty() || self.usual == Some(true);
        if usual {
            make_room(tx, &all).await?;
        }
        let id = store::add_address(tx.db(), customer, &address, usual).await?;
        tx.record(ADDRESS, id, "created");
        let version = Version::new(1);
        Ok(ChangedAddress { id, version })
    }
}

fn find(all: &[SavedAddress], id: i64) -> Result<&SavedAddress, CommandError> {
    let found = all.iter().find(|one| one.id == id);
    found.ok_or(CommandError::NotFound("address"))
}

impl Command for EditAddress {
    const NAME: &'static str = "customer.edit_address";
    const ACCESS: Access = Access::Public;
    type Output = ChangedAddress;

    async fn run(&self, tx: &mut Tx) -> Result<ChangedAddress, CommandError> {
        let (_, all) = own(tx).await?;
        let old = find(&all, self.id)?;
        let id = old.id;
        let version = self.version.check(old.version)?;
        let address = self.address.check()?;
        let becomes_usual = self.usual == Some(true) && !old.usual;
        if address == old.address && !becomes_usual {
            tx.nothing_to_record();
            let version = old.version;
            return Ok(ChangedAddress { id, version });
        }
        if becomes_usual {
            make_room(tx, &all).await?;
            store::set_usual(tx.db(), id, true).await?;
        }
        store::save_address(tx.db(), id, version, &address).await?;
        tx.record(ADDRESS, id, "edited");
        Ok(ChangedAddress { id, version })
    }
}

impl Command for DeleteAddress {
    const NAME: &'static str = "customer.delete_address";
    const ACCESS: Access = Access::Public;
    type Output = ();

    async fn run(&self, tx: &mut Tx) -> Result<(), CommandError> {
        let (_, all) = own(tx).await?;
        let old = find(&all, self.id)?;
        store::delete_address(tx.db(), old.id).await?;
        tx.record(ADDRESS, old.id, "deleted");
        let others = all.iter().filter(|one| one.id != old.id);
        if old.usual
            && let Some(next) = others.min_by_key(|one| one.id)
        {
            store::set_usual(tx.db(), next.id, true).await?;
            tx.record(ADDRESS, next.id, "edited");
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn postcodes() {
        for good in ["75001", "SW1A 1AA", "12345-6789", "a", "123456789012"] {
            assert!(is_postcode(good), "{good}");
        }
        for bad in ["", " - ", "1234567890123", "75001!", "７５００１"] {
            assert!(!is_postcode(bad), "{bad}");
        }
    }
}
