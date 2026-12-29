//! Nobody can take the shop from the others by sending too much. Senders are told apart by their network address,
//! because everything else in a request can be made up. Each copy of the program counts for itself.

use std::collections::HashMap;
use std::net::{IpAddr, Ipv6Addr, SocketAddr};
use std::str::FromStr;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use axum::extract::{ConnectInfo, Request};
use axum::http::HeaderMap;
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use serde::Serialize;
use tokio::sync::{OwnedSemaphorePermit, Semaphore};
use tokio::time::timeout;

use crate::error::Failure;

const FORWARDED_FOR: &str = "x-forwarded-for";

/// Who has saved up can send as much at once as in this time.
const SAVED_SECONDS: u32 = 10;

/// Somebody who waits longer for their turn is refused.
const TURN_WITHIN: Duration = Duration::from_secs(10);

/// Then the ones that do nothing are forgotten. This is about 10 megabytes.
const MOST_SENDERS: usize = 100_000;

/// One address such as `10.0.0.5`, or many such as `10.0.0.0/8`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Network {
    start: IpAddr,
    bits: u32,
}

#[derive(Debug, PartialEq, Eq, thiserror::Error)]
#[error("\"{0}\" is not an IP address such as 10.0.0.5, or a network such as 10.0.0.0/8")]
pub struct InvalidNetwork(String);

impl FromStr for Network {
    type Err = InvalidNetwork;

    fn from_str(text: &str) -> Result<Self, InvalidNetwork> {
        let read = || {
            let (start, bits) = match text.split_once('/') {
                Some((start, bits)) => (start, Some(bits.parse().ok()?)),
                None => (text, None),
            };
            let start: IpAddr = start.parse().ok()?;
            let most = if start.is_ipv4() { 32 } else { 128 };
            let bits = bits.unwrap_or(most);
            (bits <= most).then_some(Self { start, bits })
        };
        read().ok_or_else(|| InvalidNetwork(text.to_owned()))
    }
}

impl Network {
    fn has(&self, address: IpAddr) -> bool {
        let (one, other, length) = match (self.start, address) {
            (IpAddr::V4(one), IpAddr::V4(other)) => {
                (one.to_bits().into(), other.to_bits().into(), 32)
            }
            (IpAddr::V6(one), IpAddr::V6(other)) => (one.to_bits(), other.to_bits(), 128),
            _ => return false,
        };
        // With 0 bits, all 128 would be shifted out, which is not allowed.
        let different: u128 = one ^ other;
        different.checked_shr(length - self.bits).unwrap_or(0) == 0
    }
}

/// How much one sender may do. A copy of it counts together with the first one.
#[derive(Clone)]
pub struct Limits(Arc<Shared>);

struct Shared {
    /// 0 is without a limit.
    per_minute: u32,
    /// 0 is without a limit.
    at_once: usize,
    /// Their word about the sender is believed.
    proxies: Vec<Network>,
    senders: Mutex<HashMap<IpAddr, Sender>>,
    refused: AtomicU64,
    has_warned: AtomicBool,
}

struct Sender {
    /// How many requests are left at the time `at`.
    left: f64,
    at: Instant,
    turns: Arc<Semaphore>,
}

/// For the operator.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct LimitStatus {
    /// Addresses that this copy remembers.
    pub senders: usize,
    /// Requests since the start.
    pub refused: u64,
}

/// Goes with a request, so that an expensive endpoint can count it more than once.
#[derive(Clone)]
pub(crate) struct Counted {
    limits: Limits,
    sender: IpAddr,
}

impl Counted {
    pub(crate) fn sender(&self) -> IpAddr {
        self.sender
    }

    /// One was already counted when the request came.
    pub(crate) fn count_as(&self, cost: u32) -> Result<(), Failure> {
        match cost {
            0 | 1 => Ok(()),
            _ => self.limits.count(self.sender, cost - 1, Instant::now()),
        }
    }
}

/// Whoever has an IPv6 address has at least 2^64 of them.
fn sender(address: IpAddr) -> IpAddr {
    match address.to_canonical() {
        IpAddr::V6(address) => Ipv6Addr::from_bits(address.to_bits() >> 64 << 64).into(),
        address => address,
    }
}

/// One part of `X-Forwarded-For`. Some proxies add the port.
fn read_address(text: &str) -> Option<IpAddr> {
    let text = text.trim();
    let address = text.parse().ok();
    let address = address.or_else(|| Some(text.parse::<SocketAddr>().ok()?.ip()));
    address.map(|address| address.to_canonical())
}

impl Limits {
    /// A sender may do `per_minute` requests in a minute, and `at_once` at the same time. 0 is without a limit.
    pub fn new(per_minute: u32, at_once: u32, proxies: Vec<Network>) -> Self {
        let at_once = usize::try_from(at_once).unwrap_or(usize::MAX);
        Self(Arc::new(Shared {
            per_minute,
            at_once: at_once.min(Semaphore::MAX_PERMITS),
            proxies,
            senders: Mutex::default(),
            refused: AtomicU64::new(0),
            has_warned: AtomicBool::new(false),
        }))
    }

    pub fn status(&self) -> LimitStatus {
        LimitStatus {
            senders: self.senders().len(),
            refused: self.0.refused.load(Ordering::Relaxed),
        }
    }

    fn senders(&self) -> MutexGuard<'_, HashMap<IpAddr, Sender>> {
        let senders = self.0.senders.lock();
        senders.unwrap_or_else(PoisonError::into_inner)
    }

    fn is_proxy(&self, address: IpAddr) -> bool {
        self.0.proxies.iter().any(|proxy| proxy.has(address))
    }

    /// Each proxy adds the address that it sees at the end. So this goes back from the end, for as long as it
    /// believes who has written it. What a shopper has sent stands before that, and never counts.
    fn find_sender(&self, peer: IpAddr, headers: &HeaderMap) -> IpAddr {
        let mut last = peer.to_canonical();
        if !self.is_proxy(last) {
            let is_forwarded = headers.contains_key(FORWARDED_FOR);
            if is_forwarded && !self.0.has_warned.swap(true, Ordering::Relaxed) {
                tracing::warn!(
                    "a machine that is not in ECOMMINUX_PROXIES sends X-Forwarded-For. If it is your proxy, \
                     add it, because all shoppers behind it count as one now"
                );
            }
            return sender(last);
        }
        let lines = headers.get_all(FORWARDED_FOR).iter();
        let lines: Vec<_> = lines.map(|line| line.to_str().unwrap_or("?")).collect();
        for part in lines.iter().rev().flat_map(|line| line.rsplit(',')) {
            let Some(address) = read_address(part) else {
                break;
            };
            last = address;
            if !self.is_proxy(last) {
                break;
            }
        }
        sender(last)
    }

    fn refuse(&self, wait: u64) -> Failure {
        self.0.refused.fetch_add(1, Ordering::Relaxed);
        Failure::too_many_requests(wait)
    }

    /// Counts a request, or refuses it.
    fn count(&self, sender: IpAddr, cost: u32, now: Instant) -> Result<(), Failure> {
        if self.0.per_minute == 0 {
            return Ok(());
        }
        let each_second = f64::from(self.0.per_minute) / 60.0;
        let most = (each_second * f64::from(SAVED_SECONDS)).max(1.0);
        // Otherwise, a low limit would forbid an expensive endpoint for ever.
        let cost = f64::from(cost).min(most);
        let missing = {
            let mut senders = self.senders();
            let one = self.find(&mut senders, sender, now);
            let passed = now.saturating_duration_since(one.at).as_secs_f64();
            one.left = (one.left + passed * each_second).min(most);
            one.at = one.at.max(now);
            // Many small parts do not add up exactly.
            let missing = cost - one.left;
            if missing <= 1e-6 {
                one.left -= cost;
                return Ok(());
            }
            missing
        };
        let wait = Duration::from_secs_f64(missing / each_second);
        Err(self.refuse(wait.as_secs() + 1))
    }

    fn find<'a>(
        &self,
        senders: &'a mut HashMap<IpAddr, Sender>,
        sender: IpAddr,
        now: Instant,
    ) -> &'a mut Sender {
        if senders.len() >= MOST_SENDERS && !senders.contains_key(&sender) {
            // Whoever has saved up again is like somebody new.
            let saved = Duration::from_secs(SAVED_SECONDS.into());
            let is_busy = |one: &Sender| Arc::strong_count(&one.turns) > 1;
            senders.retain(|_, one| is_busy(one) || now.saturating_duration_since(one.at) < saved);
            // So many at once are an attack. To forget them is better than to need more and more memory, and
            // to do it for half of them at least, so that it is not done for each request.
            if senders.len() >= MOST_SENDERS / 2 {
                senders.retain(|_, one| is_busy(one));
            }
        }
        senders.entry(sender).or_insert_with(|| Sender {
            left: f64::INFINITY,
            at: now,
            turns: Arc::new(Semaphore::new(self.0.at_once)),
        })
    }

    /// Waits until the sender has fewer requests at once.
    async fn turn(&self, sender: IpAddr) -> Result<Option<OwnedSemaphorePermit>, Failure> {
        if self.0.at_once == 0 {
            return Ok(None);
        }
        let turns = {
            let mut senders = self.senders();
            Arc::clone(&self.find(&mut senders, sender, Instant::now()).turns)
        };
        match timeout(TURN_WITHIN, turns.acquire_owned()).await {
            Ok(Ok(turn)) => Ok(Some(turn)),
            // Nobody closes it, so this is only the time.
            _ => Err(self.refuse(1)),
        }
    }

    /// Before everything else, so that a refused request costs almost nothing.
    pub(crate) async fn check(self, mut request: Request, next: Next) -> Response {
        let peer = request.extensions().get::<ConnectInfo<SocketAddr>>();
        let Some(&ConnectInfo(peer)) = peer else {
            tracing::error!("the server does not say who sends a request, see `with_limits`");
            return Failure::INTERNAL.into_response();
        };
        let sender = self.find_sender(peer.ip(), request.headers());
        if let Err(failure) = self.count(sender, 1, Instant::now()) {
            return failure.into_response();
        }
        let _turn = match self.turn(sender).await {
            Ok(turn) => turn,
            Err(failure) => return failure.into_response(),
        };
        let limits = self;
        let counted = Counted { limits, sender };
        request.extensions_mut().insert(counted);
        next.run(request).await
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

    use super::*;

    fn ip(text: &str) -> IpAddr {
        text.parse().unwrap()
    }

    fn limits(per_minute: u32, proxies: &[&str]) -> Limits {
        let proxies = proxies.iter().map(|text| text.parse().unwrap());
        Limits::new(per_minute, 2, proxies.collect())
    }

    #[test]
    fn networks() {
        for (network, inside, outside) in [
            ("10.0.0.5", "10.0.0.5", "10.0.0.4"),
            ("10.0.0.0/8", "10.255.1.2", "11.0.0.0"),
            ("10.1.2.3/31", "10.1.2.2", "10.1.2.4"),
            ("0.0.0.0/0", "203.0.113.9", "::1"),
            ("::/0", "2001:db8::1", "10.0.0.1"),
            ("2001:db8::/32", "2001:db8:ffff::1", "2001:db9::1"),
            ("::1", "::1", "::2"),
        ] {
            let read: Network = network.parse().unwrap();
            assert!(read.has(ip(inside)), "{network}");
            assert!(!read.has(ip(outside)), "{network}");
        }
        for wrong in [
            "",
            "proxy",
            "10.0.0.0/33",
            "::/129",
            "10.0.0/8",
            "10.0.0.0/",
            "1.2.3.4/-1",
        ] {
            let read: Result<Network, _> = wrong.parse();
            assert_eq!(read, Err(InvalidNetwork(wrong.to_owned())));
        }
    }

    #[test]
    fn a_shopper_cannot_say_who_they_are() {
        let limits = limits(60, &["10.0.0.0/8", "::1"]);
        let find = |peer: &str, lines: &[&'static str]| {
            let mut headers = HeaderMap::new();
            for line in lines {
                headers.append(FORWARDED_FOR, line.parse().unwrap());
            }
            limits.find_sender(ip(peer), &headers).to_string()
        };
        for (peer, lines, expected) in [
            ("203.0.113.9", &[][..], "203.0.113.9"),
            ("203.0.113.9", &["1.1.1.1"], "203.0.113.9"),
            ("10.0.0.1", &[], "10.0.0.1"),
            ("10.0.0.1", &["1.1.1.1"], "1.1.1.1"),
            // As IPv4 looks at an IPv6 address.
            ("::ffff:10.0.0.1", &["1.1.1.1"], "1.1.1.1"),
            // The shopper has sent the first ones.
            ("10.0.0.1", &["2.2.2.2, 1.1.1.1"], "1.1.1.1"),
            ("10.0.0.1", &["2.2.2.2", "1.1.1.1"], "1.1.1.1"),
            ("10.0.0.1", &["2.2.2.2, 1.1.1.1, 10.0.0.7"], "1.1.1.1"),
            ("10.0.0.1", &["1.1.1.1", "10.0.0.7"], "1.1.1.1"),
            ("10.0.0.1", &["1.1.1.1:5000"], "1.1.1.1"),
            ("::1", &["[2001:db8:0:1:2:3:4:5]:5000"], "2001:db8:0:1::"),
            ("::1", &["2001:db8:0:1:2:3:4:5"], "2001:db8:0:1::"),
            // Nobody can jump over a part that is wrong.
            ("10.0.0.1", &["2.2.2.2, unknown, 10.0.0.7"], "10.0.0.7"),
            ("10.0.0.1", &["2.2.2.2,"], "10.0.0.1"),
        ] {
            assert_eq!(find(peer, lines), expected, "{peer} {lines:?}");
        }
    }

    #[test]
    fn requests_come_back_with_the_time() {
        let limits = limits(60, &[]);
        let begin = Instant::now();
        let count = |address: &str, cost, after_ms| {
            let now = begin + Duration::from_millis(after_ms);
            let result = limits.count(ip(address), cost, now);
            result.map_err(|failure| failure.retry_after().unwrap())
        };
        // 1 each second, and 10 saved.
        for _ in 0..10 {
            assert_eq!(count("1.1.1.1", 1, 0), Ok(()));
        }
        assert_eq!(count("1.1.1.1", 1, 0), Err(2));
        assert_eq!(count("1.1.1.1", 1, 900), Err(1));
        assert_eq!(count("2.2.2.2", 1, 900), Ok(()));
        // The refused ones do not count.
        assert_eq!(count("1.1.1.1", 1, 1000), Ok(()));
        assert_eq!(count("1.1.1.1", 1, 1000), Err(2));
        assert_eq!(count("1.1.1.1", 5, 5000), Err(2));
        assert_eq!(count("1.1.1.1", 5, 6000), Ok(()));
        // Never more than 10 are saved, and nothing costs more than that.
        assert_eq!(count("1.1.1.1", 50, 100_000), Ok(()));
        assert_eq!(count("1.1.1.1", 1, 100_000), Err(2));
        assert_eq!(limits.status().refused, 5);
        assert_eq!(limits.status().senders, 2);
    }

    #[test]
    fn a_low_limit_lets_one_through() {
        let limits = limits(1, &[]);
        let now = Instant::now();
        assert!(limits.count(ip("1.1.1.1"), 50, now).is_ok());
        assert!(
            limits
                .count(ip("1.1.1.1"), 1, now + Duration::from_secs(59))
                .is_err()
        );
        assert!(
            limits
                .count(ip("1.1.1.1"), 1, now + Duration::from_secs(61))
                .is_ok()
        );
    }

    /// The memory has a limit, and whoever is busy is not forgotten.
    #[tokio::test]
    async fn an_attack_from_many_addresses_needs_little_memory() {
        let limits = limits(60, &[]);
        let now = Instant::now();
        let busy = ip("9.9.9.9");
        let turn = limits.turn(busy).await.ok().flatten();
        for _ in 0..10 {
            assert!(limits.count(busy, 1, now).is_ok());
        }
        let most = u32::try_from(MOST_SENDERS).unwrap();
        for n in 0..most * 2 {
            let address = std::net::Ipv4Addr::from_bits(n + 1_000_000).into();
            assert!(limits.count(address, 1, now).is_ok());
            assert!(limits.senders().len() <= MOST_SENDERS);
        }
        assert!(limits.count(busy, 1, now).is_err());
        drop(turn);
    }
}
