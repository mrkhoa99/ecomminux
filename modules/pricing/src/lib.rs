//! Prices: what a variant costs in each market. Other modules use only [`api`].

pub mod api;
mod calculate;
mod check;
mod commands;
mod currency;
mod current;
mod lists;
mod load;
mod periods;
mod queries;
mod store;

use catalog::api::BEFORE_CHANGE_CURRENCY;
use ecomminux_kernel::access::{Access, Permission};
use ecomminux_kernel::api::{Endpoint, Method};
use ecomminux_kernel::hook::{Hook, Place};
use ecomminux_kernel::{Migrator, Module};

/// The module, for the list in `main`.
pub struct Pricing;

impl Module for Pricing {
    fn name(&self) -> &'static str {
        "pricing"
    }
    fn needs(&self) -> &'static [&'static str] {
        &["catalog", "customer"]
    }
    fn permissions(&self) -> &'static [Permission] {
        &[api::VIEW, api::EDIT]
    }
    fn places(&self) -> Vec<Place> {
        vec![api::UNIT_PRICE.into()]
    }
    fn hooks(&self) -> Vec<Hook> {
        vec![Hook::check(&BEFORE_CHANGE_CURRENCY, currency::is_unused)]
    }
    fn endpoints(&self) -> Vec<Endpoint> {
        let view = Access::Needs(&api::VIEW);
        vec![
            Endpoint::command::<api::SetBasePrices>(
                Method::Put,
                "/markets/{market}/base-prices",
                "Sets or removes the base prices of variants in a market",
            ),
            Endpoint::file::<api::LoadBasePrices>(
                Method::Post,
                "/base-prices",
                "Sets the base prices of many variants from a file",
            ),
            Endpoint::read(
                "/products/{id}/base-prices",
                "Shows the base prices of all variants of a product, in each market",
                view,
                queries::prices_of_product,
            ),
            Endpoint::list(
                "/markets/{market}/missing-prices",
                "Lists the variants that cannot be sold in a market because they have no price",
                view,
                queries::list_missing_prices,
            ),
            Endpoint::command::<api::AddPriceList>(
                Method::Post,
                "/price-lists",
                "Adds a price list to a market, such as for a sale or a group of customers",
            ),
            Endpoint::command::<api::EditPriceList>(
                Method::Put,
                "/price-lists/{id}",
                "Changes the name and the period of a price list",
            ),
            Endpoint::list(
                "/price-lists",
                "Lists the price lists with their period and group of customers",
                view,
                queries::list_price_lists,
            ),
            Endpoint::command::<api::SetListPrices>(
                Method::Put,
                "/price-lists/{id}/prices",
                "Sets or removes the prices of a price list",
            ),
            Endpoint::list(
                "/price-lists/{id}/prices",
                "Lists the prices of a price list",
                view,
                queries::list_list_prices,
            ),
            Endpoint::read(
                "/markets/{market}/variants/{variant}/price",
                "Shows what a variant costs in a market, at any time and for any group of customers and quantity",
                view,
                queries::current_price,
            ),
            Endpoint::read(
                "/channels/{channel}/prices",
                "Shows what variants cost for the caller in a channel",
                Access::Public,
                queries::prices_for_shoppers,
            ),
        ]
    }
    fn migrations(&self) -> Option<Migrator> {
        Some(sqlx::migrate!())
    }
}
