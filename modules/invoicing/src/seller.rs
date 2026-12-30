//! The company that sells in a market, and its numbers.

use catalog::api::{is_country, markets};
use ecomminux_kernel::access::Access;
use ecomminux_kernel::command::{Command, CommandError, Problems, Tx, Version};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::api::{EDIT, SELLER};
use crate::store::{self, Seller};
use crate::write::WriteWaiting;

const LONGEST: usize = 200;
const LONGEST_PREFIX: usize = 20;

/// The company as it is on a document. Old documents have it too, so a new field must be optional.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub(crate) struct Details {
    pub(crate) name: String,
    pub(crate) street: String,
    pub(crate) city: String,
    pub(crate) postcode: Option<String>,
    pub(crate) country: String,
    pub(crate) tax_number: String,
}

/// Replaces the seller of a market. Orders that wait for an invoice get it then.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct SetSeller {
    pub market: i64,
    /// The version that the caller read, or `None` if there was no seller.
    pub version: Option<Version>,
    pub name: String,
    pub street: String,
    pub city: String,
    pub postcode: Option<String>,
    /// Such as `FR`.
    pub country: String,
    /// The VAT number, or another one from the tax office.
    pub tax_number: String,
    /// 1 to 20 letters, digits, `-` and `/`, such as `INV-`. The last one is not a digit. Markets of one company can share it.
    pub invoice_prefix: String,
    /// It can be the same.
    pub credit_prefix: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SavedSeller {
    /// Send it with the next change.
    pub version: Version,
}

fn is_prefix(text: &str) -> bool {
    let is_allowed = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '/';
    let ends_well = !text.ends_with(|c: char| c.is_ascii_digit());
    (1..=LONGEST_PREFIX).contains(&text.len()) && text.chars().all(is_allowed) && ends_well
}

impl SetSeller {
    fn check(&self) -> Result<Seller, CommandError> {
        let mut problems = Problems::default();
        let mut text = |field: &str, value: &str| {
            let value = value.trim().to_owned();
            let is_valid = (1..=LONGEST).contains(&value.chars().count())
                && !value.contains(|c: char| c.is_control());
            problems.check(is_valid, field, "invalid", "Enter 1 to 200 characters");
            value
        };
        let details = Details {
            name: text("name", &self.name),
            street: text("street", &self.street),
            city: text("city", &self.city),
            postcode: self.postcode.as_ref().map(|code| text("postcode", code)),
            country: self.country.clone(),
            tax_number: text("tax_number", &self.tax_number),
        };
        let message = "Enter a country code with two letters, such as FR or GB";
        problems.check(is_country(&self.country), "country", "unknown", message);
        let message = "Enter 1 to 20 letters, digits, - or /, and no digit at the end";
        for (field, prefix) in self.prefixes() {
            problems.check(is_prefix(prefix), field, "invalid", message);
        }
        problems.into_result()?;
        Ok(Seller {
            details,
            invoice_prefix: self.invoice_prefix.clone(),
            credit_prefix: self.credit_prefix.clone(),
        })
    }

    fn prefixes(&self) -> [(&'static str, &str); 2] {
        [
            ("invoice_prefix", &self.invoice_prefix),
            ("credit_prefix", &self.credit_prefix),
        ]
    }
}

impl Command for SetSeller {
    const NAME: &'static str = "invoicing.set_seller";
    const ACCESS: Access = Access::Needs(&EDIT);
    type Output = SavedSeller;

    async fn run(&self, tx: &mut Tx) -> Result<SavedSeller, CommandError> {
        let new = self.check()?;
        let all = markets(tx.db()).await?;
        if !all.iter().any(|market| market.id == self.market) {
            return Err(CommandError::NotFound("market"));
        }
        // No order can begin to wait now, so the job below finds all of them.
        store::lock(tx.db()).await?;
        let old = store::seller(tx.db(), self.market).await?;
        let version = match (&old, self.version) {
            (Some((old, _)), Some(read)) => read.check(*old)?,
            (None, None) => Version::new(1),
            (None, Some(_)) => return Err(CommandError::NotFound("seller")),
            (Some(_), None) => {
                let problem = "somebody has set this already, so read it first";
                return Err(CommandError::Conflict(problem));
            }
        };
        if let Some((version, old)) = &old
            && *old == new
        {
            tx.nothing_to_record();
            return Ok(SavedSeller { version: *version });
        }
        store::save_seller(tx.db(), self.market, version, &new).await?;
        let mut problems = Problems::default();
        for (field, prefix) in self.prefixes() {
            let is_own = store::use_prefix(tx.db(), prefix, &new.details.tax_number).await?;
            let message = "Another tax number uses this prefix, so choose a new one";
            problems.check(is_own, field, "taken", message);
        }
        problems.into_result()?;
        let action = if old.is_none() { "created" } else { "edited" };
        tx.record(SELLER, self.market, action);
        if old.is_none() {
            let market = self.market;
            tx.add_job(&WriteWaiting { market }).await?;
        }
        Ok(SavedSeller { version })
    }
}
