//! Calculates a past order again, for staff.

use checkout::api::{Calculation, TotalsAgain};
use ecomminux_kernel::api::Read;
use ecomminux_kernel::command::{CommandError, Database};
use schemars::JsonSchema;
use serde::Serialize;
use serde_json::{Value, json};

use crate::queries::OneOrder;
use crate::store::{self, Order};

/// A past order, calculated again from its own facts.
#[derive(Clone, Debug, Serialize, JsonSchema)]
#[non_exhaustive]
pub struct OrderAgain {
    pub same: bool,
    /// The parts of the result that are not as in the order, such as `tax`.
    pub differences: Vec<&'static str>,
    pub result: TotalsAgain,
    /// The facts.
    pub record: Calculation,
}

/// The parts of the result that are not as in the order.
fn differences(order: &Order, again: &TotalsAgain) -> Vec<&'static str> {
    let old = &order.summary;
    let lines = order.lines.iter();
    let lines = lines.map(|line| (line.total, line.discount, line.tax));
    let new = again.lines.iter();
    let new = new.map(|line| (line.total, line.discount, line.tax));
    let discounts = order.discounts.as_array().into_iter().flatten();
    let discounts = discounts.map(|own| json!({"name": own["name"], "amount": own["amount"]}));
    let discounts = Value::Array(discounts.collect());
    let parts = [
        ("lines", lines.eq(new)),
        ("discounts", discounts == json!(again.discounts)),
        ("goods", old.goods == again.goods),
        ("discount", old.discount == again.discount),
        ("shipping", old.shipping == again.shipping),
        ("tax", old.tax == again.tax),
        ("total", old.total == again.total),
        ("taxes", order.taxes == json!(again.taxes)),
    ];
    let other = parts.into_iter().filter(|(_, is_same)| !is_same);
    other.map(|(name, _)| name).collect()
}

pub(crate) async fn again(database: &Database, id: i64) -> Result<OrderAgain, CommandError> {
    let order = crate::api::order(database, id).await?;
    let record = store::calculation(database.read(), id).await?;
    let record = record.ok_or(CommandError::NotFound("calculation"))?;
    let result = record.again()?;
    let differences = differences(&order, &result);
    Ok(OrderAgain {
        same: differences.is_empty(),
        differences,
        result,
        record,
    })
}

pub(crate) async fn calculation(read: Read<OneOrder>) -> Result<OrderAgain, CommandError> {
    again(&read.database, read.input.order).await
}
