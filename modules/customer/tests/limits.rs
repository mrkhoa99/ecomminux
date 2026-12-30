//! Guessing passwords is slow (spec 063).

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

use customer::Customers;
use ecomminux_kernel::Module;

#[test]
fn passwords_count_as_many_requests() {
    let endpoints = Customers.endpoints();
    let expensive = endpoints.iter().filter(|one| one.cost() > 1);
    let expensive: Vec<_> = expensive
        .map(|one| format!("{:?} {} {}", one.method(), one.address(), one.cost()))
        .collect();
    let expected = [
        "Post /accounts 50",
        "Post /sessions 50",
        "Post /password-resets 50",
        "Put /password 50",
        "Put /me/password 50",
        "Post /me/email-changes 50",
        "Get /me/data 50",
        "Delete /me 50",
    ];
    assert_eq!(expensive, expected);
}
