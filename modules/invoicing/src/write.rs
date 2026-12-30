//! Compares each changed order with its documents, and writes the missing ones.

use std::time::Duration;

use catalog::api::market_time_zone;
use ecomminux_kernel::access::{Access, Caller};
use ecomminux_kernel::api::TimeZone;
use ecomminux_kernel::change::{Change, Follow};
use ecomminux_kernel::command::{Command, CommandError, Database, Tx};
use ecomminux_kernel::job::{Job, Work};
use ecomminux_kernel::money::{Amount, MoneyError};
use payment::api::{REFUNDED, payments_of_moves, refunds};
use sales::api::{
    ORDER, Order, State, confirmed_orders, line_rates, order_now, orders_of_payments,
};
use serde::{Deserialize, Serialize};

use crate::api::DOCUMENT;
use crate::credit::{RateSums, left, split, total};
use crate::store::{self, Buyer, Content, Document, Kind, Line, NewDocument, Seller};

const CALLER: Caller = Caller::system("invoicing");

const PAGE: i64 = 100;

fn wrong(error: MoneyError) -> CommandError {
    CommandError::internal(format!("the sums of a document: {error}"))
}

fn buyer(order: &Order) -> Buyer {
    let from = order.address.clone();
    Buyer {
        name: from.name,
        company: from.company,
        street: from.street,
        city: from.city,
        region: from.region,
        postcode: from.postcode,
        country: from.country,
    }
}

/// The invoice of an order, for its whole total.
async fn invoice(tx: &mut Tx, order: &Order, seller: &Seller) -> Result<Content, CommandError> {
    let summary = &order.summary;
    let rates = line_rates(tx.db(), summary.id).await?;
    let mut rates = rates.unwrap_or_default().into_iter();
    let lines = order.lines.iter().map(|line| Line {
        sku: line.sku.clone(),
        name: line.name.clone(),
        options: line.options.clone(),
        quantity: line.quantity,
        total: line.total,
        discount: line.discount,
        tax: line.tax,
        percent: rates
            .next()
            .map(|rate| rate.to_string().trim_end_matches('%').to_owned()),
    });
    let lines = lines.collect();
    let taxes: Vec<RateSums> = serde_json::from_value(order.taxes.clone())
        .map_err(|error| CommandError::internal(format!("the taxes of an order: {error}")))?;
    let currency = summary.total.currency();
    let net = total(&taxes, currency, |one| one.net).map_err(wrong)?;
    // Otherwise, the credit notes could not add up either.
    let gross = total(&taxes, currency, |one| one.gross).map_err(wrong)?;
    if gross != summary.total || net.add(summary.tax) != Ok(gross) {
        return Err(CommandError::internal(
            "the taxes of an order do not add up",
        ));
    }
    let time_zone = Some(market_time_zone(tx.db(), summary.market).await?);
    Ok(Content {
        order_number: summary.number.clone(),
        seller: seller.details.clone(),
        buyer: buyer(order),
        prices_include_tax: summary.prices_include_tax,
        lines,
        goods: Some(summary.goods),
        discount: Some(summary.discount),
        shipping: summary.shipping,
        shipping_name: order.shipping_name.clone(),
        taxes,
        net,
        tax: summary.tax,
        total: summary.total,
        time_zone,
    })
}

/// A credit note for this amount. `rest` is what is left of the invoice. The buyer is that of the invoice, because staff can have removed
/// the name from the order.
fn credit_note(
    order: &Order,
    buyer: &Buyer,
    seller: &Seller,
    amount: Amount,
    rest: &[RateSums],
    time_zone: TimeZone,
) -> Result<Content, MoneyError> {
    let taxes = split(amount, rest)?;
    let currency = amount.currency();
    Ok(Content {
        order_number: order.summary.number.clone(),
        seller: seller.details.clone(),
        buyer: buyer.clone(),
        prices_include_tax: order.summary.prices_include_tax,
        lines: Vec::new(),
        goods: None,
        discount: None,
        shipping: None,
        shipping_name: None,
        net: total(&taxes, currency, |one| one.net)?,
        tax: total(&taxes, currency, |one| one.tax)?,
        taxes,
        total: amount,
        time_zone: Some(time_zone),
    })
}

async fn add(tx: &mut Tx, new: &NewDocument<'_>) -> Result<i64, CommandError> {
    let id = store::add(tx.db(), new).await?;
    tx.record(DOCUMENT, id, "created");
    Ok(id)
}

/// Takes back every refund that is done, and the rest if the order is cancelled.
async fn credit(
    tx: &mut Tx,
    order: &Order,
    seller: &Seller,
    (invoice, invoiced): (i64, &Content),
    old: &[Document],
) -> Result<(), CommandError> {
    let summary = &order.summary;
    let done = match summary.payment {
        Some(payment) => refunds(tx.db(), payment).await?,
        None => Vec::new(),
    };
    let new = done.iter().filter(|refund| {
        let mut credited = old.iter();
        !credited.any(|one| one.refund == Some(refund.id))
    });
    let mut wanted: Vec<_> = new
        .map(|refund| (Some(refund.id), refund.amount.minor()))
        .collect();
    if summary.state == State::Cancelled {
        wanted.push((None, i64::MAX));
    }
    let gone = old.iter().filter(|one| one.kind == Kind::CreditNote);
    let gone = gone.flat_map(|one| &one.content.taxes);
    let mut rest = left(&invoiced.taxes, gone).map_err(wrong)?;
    let currency = summary.total.currency();
    for (refund, minor) in wanted {
        let most = total(&rest, currency, |one| one.gross).map_err(wrong)?;
        // After a cancelled order was taken back, its refunds only move the money.
        if most.minor() == 0 {
            break;
        }
        let amount = Amount::from_minor(minor.min(most.minor()), currency);
        let zone = market_time_zone(tx.db(), summary.market).await?;
        let content =
            credit_note(order, &invoiced.buyer, seller, amount, &rest, zone).map_err(wrong)?;
        rest = left(&rest, content.taxes.iter()).map_err(wrong)?;
        let new = NewDocument {
            kind: Kind::CreditNote,
            prefix: &seller.credit_prefix,
            order: summary.id,
            invoice: Some(invoice),
            refund,
            market: summary.market,
            content: &content,
        };
        add(tx, &new).await?;
    }
    Ok(())
}

/// The documents must be locked.
async fn look_at(tx: &mut Tx, id: i64) -> Result<(), CommandError> {
    let order = order_now(tx.db(), id).await?;
    let summary = &order.summary;
    if summary.state == State::Pending {
        return Ok(());
    }
    let old = store::of_order(tx.db(), id).await?;
    let known = old.iter().find(|one| one.kind == Kind::Invoice);
    let seller = store::seller(tx.db(), summary.market).await?;
    let seller = seller.map(|(_, seller)| seller);
    // An order that was cancelled first needs no invoice, because everything would be taken back.
    let is_waiting = known.is_none() && seller.is_none() && summary.state == State::Confirmed;
    store::set_waiting(tx.db(), id, summary.market, is_waiting).await?;
    let Some(seller) = seller else { return Ok(()) };
    if let Some(known) = known {
        let invoice = (known.id, &known.content);
        return credit(tx, &order, &seller, invoice, &old).await;
    }
    if summary.state != State::Confirmed {
        return Ok(());
    }
    let content = invoice(tx, &order, &seller).await?;
    let new = NewDocument {
        kind: Kind::Invoice,
        prefix: &seller.invoice_prefix,
        order: id,
        invoice: None,
        refund: None,
        market: summary.market,
        content: &content,
    };
    let invoice = add(tx, &new).await?;
    credit(tx, &order, &seller, (invoice, &content), &[]).await
}

/// Writes what is missing for these orders. It can run as often as you like.
#[derive(Default)]
pub(crate) struct WriteDocuments {
    orders: Vec<i64>,
    /// Their orders count too.
    refunds: Vec<i64>,
}

impl Command for WriteDocuments {
    const NAME: &'static str = "invoicing.write";
    const ACCESS: Access = Access::Public;
    /// The follower sends up to 500 changes at once.
    const LIMIT: Duration = Duration::from_secs(60);
    type Output = ();

    async fn run(&self, tx: &mut Tx) -> Result<(), CommandError> {
        tx.nothing_to_record();
        let mut orders = self.orders.clone();
        if !self.refunds.is_empty() {
            let payments = payments_of_moves(tx.db(), &self.refunds).await?;
            orders.extend(orders_of_payments(tx.db(), &payments).await?);
        }
        // The oldest order has the first number.
        orders.sort_unstable();
        orders.dedup();
        store::lock(tx.db()).await?;
        for order in orders {
            look_at(tx, order).await?;
        }
        Ok(())
    }
}

async fn write(database: &Database, orders: Vec<i64>) -> Result<(), CommandError> {
    let write = WriteDocuments {
        orders,
        refunds: Vec::new(),
    };
    database.execute(&CALLER, &write).await
}

pub(crate) struct FollowOrders;

impl Follow for FollowOrders {
    const NAME: &'static str = "invoicing.orders";
    const KINDS: &'static [&'static str] = &[ORDER, REFUNDED];
    type Update = WriteDocuments;

    fn update(changes: &[Change]) -> WriteDocuments {
        let of = |kind: &str| {
            let own = changes.iter().filter(|one| one.kind == kind);
            let finished = own.filter(|one| one.action != "created");
            finished.map(|one| one.record_id).collect()
        };
        WriteDocuments {
            orders: of(ORDER),
            refunds: of(REFUNDED),
        }
    }

    async fn build(database: &Database) -> Result<(), CommandError> {
        let mut after = 0;
        loop {
            let orders = confirmed_orders(database, after, PAGE).await?;
            let Some(last) = orders.last() else { break };
            after = *last;
            write(database, orders).await?;
        }
        // Invoices of orders that were cancelled meanwhile.
        let mut after = 0;
        loop {
            let found = store::invoiced(database.read(), after, PAGE).await?;
            let Some((last, _)) = found.last() else {
                return Ok(());
            };
            after = *last;
            write(database, found.iter().map(|(_, order)| *order).collect()).await?;
        }
    }
}

/// Writes the invoices of a market that has a seller now.
#[derive(Debug, Serialize, Deserialize)]
pub(crate) struct WriteWaiting {
    pub(crate) market: i64,
}

impl Job for WriteWaiting {
    const NAME: &'static str = "invoicing.write_waiting";

    async fn run(&self, work: &Work) -> Result<(), CommandError> {
        let database = work.database();
        let mut after = None;
        loop {
            let orders = store::waiting(database.read(), Some(self.market), after, PAGE).await?;
            after = orders.last().copied();
            if after.is_none() {
                return Ok(());
            }
            write(database, orders).await?;
        }
    }
}
