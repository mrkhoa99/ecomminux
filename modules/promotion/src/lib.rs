//! Promotions: discounts for a cart. Other modules use only [`api`].

pub mod api;
mod calculate;
mod cart;
mod check;
mod commands;
mod coupons;
mod currency;
mod queries;
mod record;
mod store;

use catalog::api::BEFORE_CHANGE_CURRENCY;
use ecomminux_kernel::access::{Access, Permission};
use ecomminux_kernel::api::{Endpoint, Method};
use ecomminux_kernel::hook::Hook;
use ecomminux_kernel::{Migrator, Module};

/// The module, for the list in `main`.
pub struct Promotions;

impl Module for Promotions {
    fn name(&self) -> &'static str {
        "promotion"
    }
    fn needs(&self) -> &'static [&'static str] {
        &["catalog", "pricing"]
    }
    fn permissions(&self) -> &'static [Permission] {
        &[api::VIEW, api::EDIT]
    }
    fn hooks(&self) -> Vec<Hook> {
        vec![Hook::check(&BEFORE_CHANGE_CURRENCY, currency::is_unused)]
    }
    fn endpoints(&self) -> Vec<Endpoint> {
        let view = Access::Needs(&api::VIEW);
        vec![
            Endpoint::command::<api::AddPromotion>(
                Method::Post,
                "/promotions",
                "Adds a promotion to a market, such as 10 percent off",
            ),
            Endpoint::command::<api::EditPromotion>(
                Method::Put,
                "/promotions/{id}",
                "Changes a promotion",
            ),
            Endpoint::read(
                "/promotions/{id}",
                "Shows one promotion with its rules",
                view,
                queries::promotion,
            ),
            Endpoint::list(
                "/promotions",
                "Lists the promotions",
                view,
                queries::list_promotions,
            ),
            Endpoint::command::<api::AddCoupons>(
                Method::Post,
                "/promotions/{id}/coupons",
                "Adds coupon codes to a promotion",
            ),
            Endpoint::list(
                "/promotions/{id}/coupons",
                "Lists the coupon codes of a promotion, and how often they were used",
                view,
                queries::list_coupons,
            ),
            Endpoint::command::<api::EditCoupon>(
                Method::Put,
                "/coupons/{id}",
                "Changes the limit of a coupon code, or stops it",
            ),
            Endpoint::read(
                "/markets/{market}/discounts",
                "Tries which discounts a cart would get in a market",
                view,
                queries::try_cart,
            ),
        ]
    }
    fn migrations(&self) -> Option<Migrator> {
        Some(sqlx::migrate!())
    }
}
