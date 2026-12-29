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
            Endpoint::command::<api::AddPromotion>(Method::Post, "/promotions"),
            Endpoint::command::<api::EditPromotion>(Method::Put, "/promotions/{id}"),
            Endpoint::read("/promotions/{id}", view, queries::promotion),
            Endpoint::list("/promotions", view, queries::list_promotions),
            Endpoint::command::<api::AddCoupons>(Method::Post, "/promotions/{id}/coupons"),
            Endpoint::list("/promotions/{id}/coupons", view, queries::list_coupons),
            Endpoint::command::<api::EditCoupon>(Method::Put, "/coupons/{id}"),
            Endpoint::read("/markets/{market}/discounts", view, queries::try_cart),
        ]
    }
    fn migrations(&self) -> Option<Migrator> {
        Some(sqlx::migrate!())
    }
}
