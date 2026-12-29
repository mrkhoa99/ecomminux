//! A currency cannot change any more when there are amounts in it.

use catalog::api::CurrencyChange;
use ecomminux_kernel::command::CommandError;
use ecomminux_kernel::hook::Checking;

pub(crate) async fn is_unused(mut check: Checking<'_, CurrencyChange>) -> Result<(), CommandError> {
    let sql = "SELECT EXISTS (SELECT FROM shipping.method WHERE market_id = $1)";
    let market = check.input.market;
    let is_used = sqlx::query_scalar(sql)
        .bind(market)
        .fetch_one(check.db().await?)
        .await?;
    if is_used {
        check.refuse(
            "currency",
            "in_use",
            "This market has shipping methods already",
        );
    }
    Ok(())
}
