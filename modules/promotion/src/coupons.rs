//! Coupon codes: adding, changing, using and giving back.

use std::collections::HashSet;

use ecomminux_kernel::access::Access;
use ecomminux_kernel::command::{Command, CommandError, Problems, Tx, Version};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::api::{COUPON, EDIT};
use crate::store::coupons as store;

/// For one request.
const MOST_CODES: usize = 1000;

const SHORTEST_CODE: usize = 3;
const LONGEST_CODE: usize = 50;

const MOST_USES: u32 = 1_000_000_000;

const MOST_PROBLEMS: usize = 20;

/// The form in which a code is saved. Buyers do not care about large and small letters.
pub(crate) fn normal(code: &str) -> String {
    code.trim().to_ascii_uppercase()
}

/// A code can be said on the phone and stand in an address.
fn is_valid(code: &str) -> bool {
    let is_known = |c: u8| c.is_ascii_alphanumeric() || c == b'-' || c == b'_';
    (SHORTEST_CODE..=LONGEST_CODE).contains(&code.len()) && code.bytes().all(is_known)
}

/// The codes of a buyer as they are saved, for a module that keeps them. There are at most 10, each once. It does not say whether
/// they exist.
pub fn read_codes(codes: &[&str]) -> Result<Vec<String>, CommandError> {
    let codes = crate::cart::read_codes(codes)?;
    let mut problems = Problems::default();
    for (place, code) in codes.iter().enumerate() {
        let message = "Enter 3 to 50 letters, digits, hyphens or underscores";
        let field = format!("codes[{place}]");
        problems.check(is_valid(code), &field, "invalid", message);
    }
    problems.into_result()?;
    Ok(codes)
}

fn check_uses(uses: Option<u32>, problems: &mut Problems) {
    let is_valid = uses.is_none_or(|uses| (1..=MOST_USES).contains(&uses));
    let message = "Enter 1 to 1000000000, or nothing for no limit";
    problems.check(is_valid, "uses", "invalid", message);
}

/// Adds codes to a promotion that needs one. Either all are saved or none.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct AddCoupons {
    /// Of the promotion.
    pub id: i64,
    /// 1 to 1,000. Large and small letters are the same.
    pub codes: Vec<String>,
    /// In how many orders each code can be used. Without it, there is no limit.
    pub uses: Option<u32>,
}

/// In the order of the request.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SavedCoupons {
    pub coupons: Vec<NewCoupon>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct NewCoupon {
    pub id: i64,
    /// As it is saved.
    pub code: String,
    pub version: Version,
}

/// Replaces the limit, and stops a code or starts it again.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, JsonSchema)]
pub struct EditCoupon {
    pub id: i64,
    /// The version that the caller read.
    pub version: Version,
    /// It can be lower than what is used already. Without it, there is no limit.
    pub uses: Option<u32>,
    /// Without it, the code is not stopped.
    pub stopped: Option<bool>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SavedCoupon {
    pub id: i64,
    /// Send it with the next edit.
    pub version: Version,
}

impl AddCoupons {
    fn check(&self, codes: &[String], problems: &mut Problems) {
        check_uses(self.uses, problems);
        if codes.is_empty() {
            problems.add("codes", "required", "Enter a code");
        } else if codes.len() > MOST_CODES {
            problems.add("codes", "too_many", "Enter at most 1000 codes");
            return;
        }
        let mut named = HashSet::new();
        for (place, code) in codes.iter().enumerate() {
            if problems.iter().count() >= MOST_PROBLEMS {
                return;
            }
            let field = format!("codes[{place}]");
            if !is_valid(code) {
                let message = "Enter 3 to 50 letters without accents, digits, - and _";
                problems.add(field, "invalid", message);
            } else if !named.insert(code) {
                problems.add(field, "repeated", "Enter each code once");
            }
        }
    }
}

impl Command for AddCoupons {
    const NAME: &'static str = "promotion.add_coupons";
    const ACCESS: Access = Access::Needs(&EDIT);
    type Output = SavedCoupons;

    async fn run(&self, tx: &mut Tx) -> Result<SavedCoupons, CommandError> {
        let promotion = store::promotion(tx.db(), self.id).await?;
        let (market, needs_code) = promotion.ok_or(CommandError::NotFound("promotion"))?;
        let mut problems = Problems::default();
        if !needs_code {
            let message = "This promotion is for everybody. Add one that needs a code";
            problems.add("id", "needs_no_code", message);
        }
        let codes: Vec<_> = self.codes.iter().map(|code| normal(code)).collect();
        self.check(&codes, &mut problems);
        problems.into_result()?;
        let uses = self.uses.map(i64::from);
        let saved = store::add(tx.db(), self.id, market, &codes, uses).await?;
        let mut problems = Problems::default();
        let mut coupons = Vec::with_capacity(codes.len());
        for (place, code) in codes.into_iter().enumerate() {
            if let Some((id, version)) = saved.get(&code).copied() {
                tx.record(COUPON, id, "created");
                coupons.push(NewCoupon { id, code, version });
            } else if problems.iter().count() < MOST_PROBLEMS {
                let field = format!("codes[{place}]");
                problems.add(field, "taken", "This market has this code already");
            }
        }
        problems.into_result()?;
        Ok(SavedCoupons { coupons })
    }
}

impl Command for EditCoupon {
    const NAME: &'static str = "promotion.edit_coupon";
    const ACCESS: Access = Access::Needs(&EDIT);
    type Output = SavedCoupon;

    fn validate(&self, problems: &mut Problems) {
        check_uses(self.uses, problems);
    }

    async fn run(&self, tx: &mut Tx) -> Result<SavedCoupon, CommandError> {
        let old = store::lock(tx.db(), self.id).await?;
        let old = old.ok_or(CommandError::NotFound("coupon"))?;
        let version = self.version.check(old.version)?;
        let (id, uses) = (old.id, self.uses.map(i64::from));
        let stopped = self.stopped.unwrap_or(false);
        if (old.uses, old.stopped) == (uses, stopped) {
            tx.nothing_to_record();
            let version = old.version;
            return Ok(SavedCoupon { id, version });
        }
        store::save(tx.db(), id, version, uses, stopped).await?;
        tx.record(COUPON, id, "edited");
        Ok(SavedCoupon { id, version })
    }
}

/// Uses coupons for an order. Run it with [`Tx::run`] inside the command that saves the order, and late in it, because other orders
/// with the same code wait until it is saved. If one coupon is refused, the whole order fails.
///
/// The same order can use a coupon again, and it counts once.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct UseCoupons {
    pub order: i64,
    /// Those of the discounts that count, see [`Discount::coupon`](crate::api::Discount).
    pub coupons: Vec<i64>,
}

/// Gives back all coupons of an order that is cancelled or was never paid. A second time does nothing.
///
/// The caller must hold the lock of the order, so that it does not use coupons at the same time.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct GiveBackCoupons {
    pub order: i64,
}

impl Command for UseCoupons {
    const NAME: &'static str = "promotion.use_coupons";
    const ACCESS: Access = Access::Needs(&EDIT);
    type Output = ();

    async fn run(&self, tx: &mut Tx) -> Result<(), CommandError> {
        let found = store::lock_for_order(tx.db(), self.order, &self.coupons).await?;
        let mut problems = Problems::default();
        let mut new = Vec::new();
        for (place, id) in self.coupons.iter().enumerate() {
            let coupon = found.iter().find(|coupon| coupon.id == *id);
            let coupon = coupon.ok_or(CommandError::NotFound("coupon"))?;
            if coupon.already_used || new.contains(id) {
                continue;
            }
            let problem = if coupon.stopped {
                Some(("stopped", "This code is stopped"))
            } else if coupon.used_up {
                Some(("used_up", "This code is used up"))
            } else if !coupon.running {
                Some(("not_running", "The promotion of this code is not running"))
            } else {
                None
            };
            if let Some((code, message)) = problem {
                problems.add(format!("coupons[{place}]"), code, message);
            }
            new.push(*id);
        }
        problems.into_result()?;
        if new.is_empty() {
            tx.nothing_to_record();
            return Ok(());
        }
        store::use_for(tx.db(), self.order, &new).await?;
        for id in new {
            tx.record(COUPON, id, "used");
        }
        Ok(())
    }
}

impl Command for GiveBackCoupons {
    const NAME: &'static str = "promotion.give_back_coupons";
    const ACCESS: Access = Access::Needs(&EDIT);
    type Output = ();

    async fn run(&self, tx: &mut Tx) -> Result<(), CommandError> {
        let given_back = store::give_back(tx.db(), self.order).await?;
        if given_back.is_empty() {
            tx.nothing_to_record();
        }
        for id in given_back {
            tx.record(COUPON, id, "given_back");
        }
        Ok(())
    }
}
