//! Notices a sender who enters wrong passwords for many accounts. Each account alone sees too few of them to be blocked.

use std::collections::{HashMap, HashSet};
use std::hash::{BuildHasher, RandomState};
use std::net::IpAddr;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

/// A shop or a school with one address has some people who mistype at the same time, but hardly so many.
const MANY: usize = 20;

const WITHIN: Duration = Duration::from_secs(15 * 60);

/// More at once are forgotten, so that an attack never needs much memory.
const MOST_SENDERS: usize = 10_000;

struct Sender {
    since: Instant,
    /// Only numbers made from the names, and never more than [`MANY`].
    accounts: HashSet<u64>,
}

/// Only in memory. Each copy of the program counts for itself.
#[derive(Default)]
pub(super) struct Guesses {
    /// Different in each copy, so nobody can choose names with the same number.
    numbers: RandomState,
    senders: Mutex<HashMap<IpAddr, Sender>>,
}

impl Guesses {
    /// Says true once in 15 minutes for a sender, when there are many accounts.
    pub(super) fn note(&self, sender: IpAddr, account: &str, now: Instant) -> bool {
        let account = self.numbers.hash_one(account);
        let is_over = |one: &Sender| now.saturating_duration_since(one.since) >= WITHIN;
        let senders = self.senders.lock();
        let mut senders = senders.unwrap_or_else(PoisonError::into_inner);
        if senders.len() >= MOST_SENDERS && !senders.contains_key(&sender) {
            senders.retain(|_, one| !is_over(one));
            if senders.len() >= MOST_SENDERS / 2 {
                senders.clear();
            }
        }
        let new = || Sender {
            since: now,
            accounts: HashSet::new(),
        };
        let one = senders.entry(sender).or_insert_with(new);
        if is_over(one) {
            *one = new();
        }
        one.accounts.len() < MANY && one.accounts.insert(account) && one.accounts.len() == MANY
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ONE: IpAddr = IpAddr::V4(std::net::Ipv4Addr::new(203, 0, 113, 5));
    const OTHER: IpAddr = IpAddr::V4(std::net::Ipv4Addr::new(203, 0, 113, 6));

    /// How often it says true for the accounts with these numbers.
    fn told(
        guesses: &Guesses,
        sender: IpAddr,
        accounts: std::ops::Range<u32>,
        now: Instant,
    ) -> usize {
        accounts
            .filter(|number| guesses.note(sender, &number.to_string(), now))
            .count()
    }

    #[test]
    fn many_accounts_are_told_once() {
        let (guesses, now) = (Guesses::default(), Instant::now());
        assert_eq!(told(&guesses, ONE, 0..19, now), 0);
        // The same ones again, and somebody else.
        assert_eq!(told(&guesses, ONE, 0..19, now), 0);
        assert_eq!(told(&guesses, OTHER, 19..38, now), 0);
        assert_eq!(told(&guesses, ONE, 19..20, now), 1);
        assert_eq!(told(&guesses, ONE, 20..500, now), 0);
    }

    #[test]
    fn it_begins_again_after_a_while() {
        let (guesses, now) = (Guesses::default(), Instant::now());
        assert_eq!(told(&guesses, ONE, 0..19, now), 0);
        assert_eq!(told(&guesses, ONE, 19..38, now + WITHIN), 0);
        assert_eq!(told(&guesses, ONE, 38..39, now + WITHIN), 1);
        assert_eq!(told(&guesses, ONE, 0..100, now + WITHIN * 2), 1);
    }

    #[test]
    fn many_senders_need_little_memory() {
        let (guesses, now) = (Guesses::default(), Instant::now());
        for number in 0..50_000 {
            guesses.note(IpAddr::V4(number.into()), "ada", now);
        }
        assert!(
            guesses
                .senders
                .lock()
                .is_ok_and(|all| all.len() <= MOST_SENDERS)
        );
    }
}
