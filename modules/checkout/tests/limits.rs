//! Guessing coupon codes is slow (spec 081).

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

use checkout::Checkout;
use ecomminux_kernel::Module;

#[test]
fn codes_count_as_many_requests() {
    let endpoints = Checkout.endpoints();
    let expensive = endpoints.iter().filter(|one| one.cost() > 1);
    let expensive: Vec<_> = expensive
        .map(|one| format!("{:?} {} {}", one.method(), one.address(), one.cost()))
        .collect();
    assert_eq!(expensive, ["Put /channels/{channel}/codes 50"]);
}
