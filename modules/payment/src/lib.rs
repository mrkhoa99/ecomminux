//! Payments and the companies that take them. Other modules use only [`api`].

pub mod api;
mod cancel;
mod later;
mod methods;
mod moves;
mod notice;
mod provider;
mod queries;
mod settle;
mod store;
mod take;
mod test_provider;

use ecomminux_kernel::access::{Access, Permission};
use ecomminux_kernel::api::{Endpoint, Method};
use ecomminux_kernel::hook::Place;
use ecomminux_kernel::job::JobKind;
use ecomminux_kernel::{Migrator, Module};

/// The module, for the list in `main`.
pub struct Payments;

impl Module for Payments {
    fn name(&self) -> &'static str {
        "payment"
    }
    fn needs(&self) -> &'static [&'static str] {
        &["catalog"]
    }
    fn permissions(&self) -> &'static [Permission] {
        &[
            api::VIEW,
            api::EDIT,
            api::RECEIVE,
            api::CAPTURE,
            api::REFUND,
        ]
    }
    fn places(&self) -> Vec<Place> {
        vec![provider::PROVIDERS.into()]
    }
    fn endpoints(&self) -> Vec<Endpoint> {
        let view = Access::Needs(&api::VIEW);
        vec![
            Endpoint::read("/channels/{channel}", Access::Public, queries::channel),
            Endpoint::read("/providers", view, queries::list_providers),
            Endpoint::command::<api::SetMethods>(Method::Put, "/markets/{market}"),
            Endpoint::read("/markets/{market}", view, queries::market),
            Endpoint::message("/notices/{provider}", notice::take),
            Endpoint::command::<api::TryPayment>(Method::Post, "/trials"),
            Endpoint::read("/payments/{payment}", view, queries::payment),
            Endpoint::command::<api::ReceivePayment>(Method::Post, "/payments/{payment}/receive"),
            Endpoint::command::<api::CapturePayment>(Method::Post, "/payments/{payment}/capture"),
            Endpoint::command::<api::NewRefund>(Method::Post, "/payments/{payment}/refunds"),
            Endpoint::command::<api::ReleasePayment>(Method::Post, "/payments/{payment}/release"),
            Endpoint::read("/payments/{payment}/money", view, moves::money),
            Endpoint::list("/owed-payments", view, cancel::list_owed),
            Endpoint::list("/payments", view, queries::list_payments),
        ]
    }
    fn jobs(&self) -> Vec<JobKind> {
        vec![
            JobKind::of::<settle::FinishPayment>(),
            JobKind::of::<notice::AskAgain>(),
            JobKind::of::<moves::FinishMove>(),
            JobKind::of::<cancel::AskCancelled>(),
        ]
    }
    fn migrations(&self) -> Option<Migrator> {
        Some(sqlx::migrate!())
    }
}
