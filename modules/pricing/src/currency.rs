//! A currency cannot change any more when there are amounts in it.

use catalog::api::CurrencyChange;
use ecomminux_kernel::command::CommandError;
use ecomminux_kernel::hook::Checking;

pub(crate) async fn is_unused(mut check: Checking<'_, CurrencyChange>) -> Result<(), CommandError> {
    let sql = "SELECT EXISTS (SELECT FROM pricing.base_price WHERE market_id = $1)
         OR EXISTS (SELECT FROM pricing.past_price WHERE market_id = $1)
         OR EXISTS (SELECT FROM pricing.list_price p JOIN pricing.price_list l ON l.id = p.list_id
             WHERE l.market_id = $1)";
    let market = check.input.market;
    let is_used = sqlx::query_scalar(sql)
        .bind(market)
        .fetch_one(check.db().await?)
        .await?;
    if is_used {
        check.refuse("currency", "in_use", "This market has prices already");
    }
    Ok(())
}
