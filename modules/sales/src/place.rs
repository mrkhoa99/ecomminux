//! Places an order: first the totals without a transaction, then everything at once.

use std::collections::{HashMap, HashSet};

use cart::api::{EmptyCart, lock_cart};
use catalog::api::{
    ChannelCode, OpenChannel, delivery_kinds, open_channel, shop_products, variants,
};
use checkout::api::{ForgetChoices, Totals, totals};
use ecomminux_kernel::access::{Access, Caller};
use ecomminux_kernel::command::{Command, CommandError, Database, Prepare, Problems, Tx};
use ecomminux_kernel::money::Amount;
use inventory::api::{ReserveStock, StockLine};
use payment::api::{NewPayment, Token, start};
use promotion::api::UseCoupons;
use serde::{Deserialize, Serialize};

use crate::api::ORDER;
use crate::number;
use crate::store::{self, Address, NewLine, NewOrder, State};

const LONGEST_TEXT: usize = 200;
const LONGEST_EMAIL: usize = 254;
const LONGEST_PHONE: usize = 50;

/// There are 2.6 million million numbers, so even a second attempt is rare.
const NUMBER_ATTEMPTS: u32 = 5;

const CART_CHANGED: CommandError =
    CommandError::Conflict("the cart has changed, so look at it again");

/// Orders the cart of the caller. The country, the postcode, the shipping method and the codes are those of the checkout.
#[derive(Clone, Serialize, Deserialize)]
pub struct PlaceOrder {
    pub channel: ChannelCode,
    /// What the buyer has seen. If it costs something else now, nothing is ordered.
    pub total: Amount,
    pub email: String,
    pub name: String,
    pub company: Option<String>,
    pub street: String,
    pub city: String,
    pub region: Option<String>,
    pub phone: Option<String>,
    /// Not needed if the total is zero.
    pub payment: Option<PaymentChoice>,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct PaymentChoice {
    /// A method that the market offers.
    pub provider: String,
    /// Not needed for a method that is paid later.
    pub token: Option<Token>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlacedOrder {
    pub id: i64,
    /// For people, such as `K7M-2QX-94T`.
    pub number: String,
}

/// An order whose total was checked. It comes only from [`PlaceOrder`].
pub struct SaveOrder {
    channel: OpenChannel,
    email: String,
    address: Address,
    totals: Totals,
    /// What the buyer pays.
    total: Amount,
    lines: Vec<NewLine>,
    /// Is everything brought to the door?
    is_shipped: bool,
    payment: Option<PaymentChoice>,
}

fn refuse(field: &str, code: &'static str, message: &str) -> CommandError {
    let mut problems = Problems::default();
    problems.add(field, code, message);
    CommandError::Invalid(problems)
}

/// Another part of the shop has other names for its fields.
fn rename(error: CommandError, name: impl Fn(&str) -> String) -> CommandError {
    let CommandError::Invalid(old) = error else {
        return error;
    };
    let mut problems = Problems::default();
    for one in old.iter() {
        problems.add(name(&one.field), one.code, &one.message);
    }
    CommandError::Invalid(problems)
}

impl PlaceOrder {
    /// Everything that needs no question. The country and the postcode come later.
    fn read_address(&self) -> Result<(String, Address), CommandError> {
        let mut problems = Problems::default();
        let mut read = |field: &str, text: Option<&String>, longest: usize| {
            let text = text.map_or("", |text| text.trim());
            let is_valid = text.chars().count() <= longest && !text.contains(char::is_control);
            let message = format!("Enter up to {longest} characters");
            problems.check(is_valid, field, "invalid", &message);
            Some(text.to_owned()).filter(|text| !text.is_empty())
        };
        let email = read("email", Some(&self.email), LONGEST_EMAIL);
        let name = read("name", Some(&self.name), LONGEST_TEXT);
        let company = read("company", self.company.as_ref(), LONGEST_TEXT);
        let street = read("street", Some(&self.street), LONGEST_TEXT);
        let city = read("city", Some(&self.city), LONGEST_TEXT);
        let region = read("region", self.region.as_ref(), LONGEST_TEXT);
        let phone = read("phone", self.phone.as_ref(), LONGEST_PHONE);
        for (field, text) in [("name", &name), ("street", &street), ("city", &city)] {
            problems.check(text.is_some(), field, "required", "Enter something");
        }
        let is_email = email.as_deref().is_some_and(is_email);
        let message = "Enter an email address, such as ada@example.com";
        problems.check(is_email, "email", "invalid", message);
        problems.into_result()?;
        let address = Address {
            name: name.unwrap_or_default(),
            company,
            street: street.unwrap_or_default(),
            city: city.unwrap_or_default(),
            region,
            postcode: None,
            country: String::new(),
            phone,
        };
        Ok((email.unwrap_or_default(), address))
    }
}

/// Only an email shows whether an address is right, so this finds mistakes in typing only.
fn is_email(text: &str) -> bool {
    let has_space = text.contains(char::is_whitespace);
    let parts = text.rsplit_once('@');
    !has_space && parts.is_some_and(|(who, host)| !who.is_empty() && !host.is_empty())
}

impl Prepare for PlaceOrder {
    type Command = SaveOrder;

    async fn prepare(
        &self,
        database: &Database,
        caller: &Caller,
    ) -> Result<SaveOrder, CommandError> {
        let (email, mut address) = self.read_address()?;
        let channel = open_channel(database, &self.channel, None).await?;
        let totals = totals(database, caller, &channel.code).await?;
        let mut problems = Problems::default();
        for missing in &totals.missing {
            problems.add("cart", missing.code(), "This is missing for an order");
        }
        problems.into_result()?;
        let total = totals.total;
        let total = total.ok_or_else(|| CommandError::internal("totals without a total"))?;
        if total != self.total {
            let message = format!("The total is now {total}");
            return Err(refuse("total", "changed", &message));
        }
        let payment = self.payment.clone().filter(|_| total.minor() > 0);
        if total.minor() > 0 && payment.is_none() {
            let message = "Choose how to pay";
            return Err(refuse("payment", "required", message));
        }
        if let Some(to) = &totals.address {
            address.country.clone_from(&to.country);
            address.postcode.clone_from(&to.postcode);
        }
        let (lines, is_shipped) = lines(database, &channel, &totals).await?;
        Ok(SaveOrder {
            channel,
            email,
            address,
            totals,
            total,
            lines,
            is_shipped,
            payment,
        })
    }
}

/// Adds the names of now to the lines, and says whether all of them are shipped.
async fn lines(
    database: &Database,
    channel: &OpenChannel,
    totals: &Totals,
) -> Result<(Vec<NewLine>, bool), CommandError> {
    let mut ids: Vec<_> = totals
        .lines
        .iter()
        .filter_map(|line| line.product)
        .collect();
    ids.sort_unstable();
    ids.dedup();
    let kinds = delivery_kinds(database.hooks())?;
    let mut db = database.read().acquire().await?;
    let products = shop_products(&mut db, &kinds, &ids).await?;
    let products: HashMap<_, _> = products.into_iter().map(|own| (own.id, own)).collect();
    let ids: Vec<_> = totals.lines.iter().map(|line| line.variant).collect();
    let known = variants(&mut *db, &kinds, &ids).await?;
    let shipped = known
        .iter()
        .filter(|own| own.delivery.is_some_and(|kind| kind.is_shipped()));
    let shipped: HashSet<_> = shipped.map(|own| own.id).collect();
    let line = |line: &checkout::api::LineTotals| {
        let product = products.get(&line.product?)?;
        let is_own = |look: &&catalog::api::Look| {
            look.channel == channel.id && look.language == channel.language
        };
        let look = product.looks.iter().find(is_own)?;
        let variant = product.variants.iter().find(|own| own.id == line.variant)?;
        Some(NewLine {
            product: product.id,
            variant: variant.id,
            sku: variant.sku.clone(),
            name: look.name.clone(),
            options: variant.options.clone(),
            quantity: line.quantity,
            total: line.total?,
            discount: line.discount?,
            tax: line.tax?,
        })
    };
    // Staff can take a product away at any moment.
    let lines = totals.lines.iter().map(line);
    let lines = lines.collect::<Option<Vec<_>>>().ok_or(CART_CHANGED)?;
    let is_shipped = lines.iter().all(|line| shipped.contains(&line.variant));
    Ok((lines, is_shipped))
}

impl Command for SaveOrder {
    const NAME: &'static str = "sales.place";
    const ACCESS: Access = Access::Public;
    type Output = PlacedOrder;

    async fn run(&self, tx: &mut Tx) -> Result<PlacedOrder, CommandError> {
        let channel = self.channel.id;
        // The lock stops another order of the same cart until this one is saved.
        let cart = lock_cart(tx, channel).await?.ok_or(CART_CHANGED)?;
        let now = cart.lines.iter().map(|line| (line.variant, line.quantity));
        let checked = self.lines.iter();
        if !now.eq(checked.map(|line| (line.variant, i64::from(line.quantity)))) {
            return Err(CART_CHANGED);
        }
        let (id, number) = self.add(tx).await?;
        store::add_lines(tx.db(), id, &self.lines).await?;
        let facts = self.totals.calculation.as_ref();
        let facts = facts.ok_or_else(|| CommandError::internal("a total without its facts"))?;
        store::add_calculation(tx.db(), id, facts).await?;

        let reserve = ReserveStock {
            order: id,
            market: self.channel.market,
            lines: self.stock_lines()?,
        };
        tx.run(&reserve).await?;
        let coupons: Vec<_> = self
            .totals
            .discounts
            .iter()
            .filter_map(|own| own.coupon)
            .collect();
        if !coupons.is_empty() {
            let using = tx.run(&UseCoupons { order: id, coupons }).await;
            using.map_err(|error| rename(error, |_| "codes".to_owned()))?;
        }
        // An order that costs nothing has no result to wait for.
        let mut is_ready = true;
        if let Some(choice) = &self.payment {
            let new = NewPayment {
                purpose: format!("{ORDER}/{id}"),
                market: self.channel.market,
                provider: choice.provider.clone(),
                token: choice.token.clone(),
                amount: self.total,
                is_shipped: self.is_shipped,
            };
            let started = start(tx, &new).await;
            let payment =
                started.map_err(|error| rename(error, |field| format!("payment.{field}")))?;
            store::set_payment(tx.db(), id, &payment).await?;
            is_ready = payment.state.lets_ship();
        }
        let channel = self.channel.code.clone();
        tx.run(&EmptyCart { channel }).await?;
        let channel = self.channel.code.clone();
        tx.run(&ForgetChoices { channel }).await?;
        tx.record(ORDER, id, "created");
        if is_ready {
            store::finish(tx.db(), id, State::Confirmed, None).await?;
            tx.record(ORDER, id, State::Confirmed.word());
        }
        let number = number::show(&number);
        Ok(PlacedOrder { id, number })
    }
}

impl SaveOrder {
    /// Adds the order with a new number.
    async fn add(&self, tx: &mut Tx) -> Result<(i64, String), CommandError> {
        let owner = tx.caller().to_string();
        let new = NewOrder {
            owner: &owner,
            channel: self.channel.id,
            market: self.channel.market,
            email: &self.email,
            address: &self.address,
            totals: &self.totals,
            total: self.total,
        };
        for _ in 0..NUMBER_ATTEMPTS {
            let number = number::new()?;
            if let Some(id) = store::add(tx.db(), &number, &new).await? {
                return Ok((id, number));
            }
        }
        Err(CommandError::internal("no free number for an order"))
    }

    fn stock_lines(&self) -> Result<Vec<StockLine>, CommandError> {
        let line = |line: &NewLine| {
            let quantity = i32::try_from(line.quantity);
            let quantity = quantity.map_err(|_| CommandError::internal("too many pieces"))?;
            Ok(StockLine {
                variant: line.variant,
                quantity,
            })
        };
        self.lines.iter().map(line).collect()
    }
}
