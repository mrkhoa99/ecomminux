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
            Endpoint::read(
                "/channels/{channel}",
                "Shows the payment methods that a buyer can choose in a channel",
                Access::Public,
                queries::channel,
            ),
            Endpoint::read(
                "/providers",
                "Lists the payment companies that the shop can use",
                view,
                queries::list_providers,
            ),
            Endpoint::command::<api::SetMethods>(
                Method::Put,
                "/markets/{market}",
                "Replaces the payment methods of a market",
            ),
            Endpoint::read(
                "/markets/{market}",
                "Shows the payment methods of a market",
                view,
                queries::market,
            ),
            Endpoint::message(
                "/notices/{provider}",
                "Takes a message of a payment company",
                notice::take,
            ),
            Endpoint::command::<api::TryPayment>(
                Method::Post,
                "/trials",
                "Tries a payment without an order, and without real money",
            ),
            Endpoint::read(
                "/payments/{payment}",
                "Shows one payment with its state",
                view,
                queries::payment,
            ),
            Endpoint::command::<api::ReceivePayment>(
                Method::Post,
                "/payments/{payment}/receive",
                "Says that the money of a payment that comes later has arrived",
            ),
            Endpoint::command::<api::CapturePayment>(
                Method::Post,
                "/payments/{payment}/capture",
                "Takes money that the payment company holds",
            ),
            Endpoint::command::<api::NewRefund>(
                Method::Post,
                "/payments/{payment}/refunds",
                "Gives back a part of a payment, or all of it",
            ),
            Endpoint::command::<api::ReleasePayment>(
                Method::Post,
                "/payments/{payment}/release",
                "Tries again to release the held money of a cancelled payment",
            ),
            Endpoint::read(
                "/payments/{payment}/money",
                "Shows what was taken from a payment, and what was given back",
                view,
                moves::money,
            ),
            Endpoint::list(
                "/owed-payments",
                "Lists the payments whose money must still be taken, given back or released, the oldest first",
                view,
                cancel::list_owed,
            ),
            Endpoint::list(
                "/payments",
                "Lists the payments",
                view,
                queries::list_payments,
            ),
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
