//! Shipping methods and what they cost. Other modules use only [`api`].

pub mod api;
mod check;
mod commands;
mod currency;
mod queries;
mod rates;
mod record;
mod store;

use std::sync::Arc;

use catalog::api::BEFORE_CHANGE_CURRENCY;
use ecomminux_kernel::access::{Access, Permission};
use ecomminux_kernel::api::{Endpoint, Method};
use ecomminux_kernel::hook::Hook;
use ecomminux_kernel::service;
use ecomminux_kernel::{Migrator, Module};

/// The module, for the list in `main`.
pub struct Shipping;

impl Module for Shipping {
    fn name(&self) -> &'static str {
        "shipping"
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
            Endpoint::command::<api::AddMethod>(Method::Post, "/methods"),
            Endpoint::command::<api::EditMethod>(Method::Put, "/methods/{id}"),
            Endpoint::read("/methods/{id}", view, queries::method),
            Endpoint::list("/methods", view, queries::list_methods),
            Endpoint::command::<api::SetWeights>(Method::Put, "/weights"),
            Endpoint::read("/weights", view, queries::weights),
            Endpoint::read("/markets/{market}/rates", view, queries::try_address),
        ]
    }
    fn services(&self) -> Vec<service::Offer> {
        vec![api::RATES.offer(Arc::new(api::OwnRates))]
    }
    fn migrations(&self) -> Option<Migrator> {
        Some(sqlx::migrate!())
    }
}
