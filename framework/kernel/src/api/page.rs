use std::fmt::Display;
use std::str::FromStr;

use schemars::JsonSchema;
use serde::Serialize;
use sha2::{Digest, Sha256};

use super::Input;
use crate::command::{CommandError, Problems};

/// The most records in one page.
const MOST: u32 = 100;

const WRONG_PLACE: &str = "Use the text in `next` of the page before, with the same filters";

/// Which part of a list a client wants.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PageRequest {
    after: Option<String>,
    limit: u32,
}

impl PageRequest {
    /// The place that the list gave with the page before. `None` for the first page.
    pub fn after<T: FromStr>(&self) -> Result<Option<T>, CommandError> {
        let place = self.after.as_deref().map(str::parse).transpose();
        place.map_err(|_| {
            let mut problems = Problems::default();
            problems.add("after", "invalid", WRONG_PLACE);
            CommandError::Invalid(problems)
        })
    }

    /// 1 to 100.
    pub fn limit(&self) -> u32 {
        self.limit
    }

    /// How many records to read for [`Page::new`].
    pub fn one_more(&self) -> i64 {
        i64::from(self.limit) + 1
    }
}

/// Some records of a list, and the place of the last one if there are more.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[schemars(inline)]
pub struct Page<T> {
    pub items: Vec<T>,
    pub next: Option<String>,
}

impl<T> Page<T> {
    /// Makes a page from [`one_more`](PageRequest::one_more) records. The extra one only shows that
    /// there are more. `place` gives what the next page gets from [`PageRequest::after`].
    pub fn new<P: Display>(mut items: Vec<T>, page: &PageRequest, place: impl Fn(&T) -> P) -> Self {
        let limit = page.limit as usize;
        let more = items.len() > limit;
        items.truncate(limit);
        let next = items
            .last()
            .filter(|_| more)
            .map(|item| place(item).to_string());
        Self { items, next }
    }
}

/// Belongs to one list with its filters, so that a place cannot be used for another one.
pub(super) struct List([u8; 8]);

impl List {
    /// Takes `limit` and `after` out of the input. The rest are the filters.
    pub(super) fn open(address: &str, input: &mut Input) -> Result<(Self, PageRequest), Problems> {
        let limit = input.address.remove("limit");
        let after = input.address.remove("after");
        let mut start = [0; 8];
        let filters = serde_json::json!([address, input.address]).to_string();
        start.copy_from_slice(&Sha256::digest(filters)[..8]);
        let list = Self(start);

        let mut problems = Problems::default();
        let limit = limit.map_or(Some(50), |text| {
            text.parse().ok().filter(|n| (1..=MOST).contains(n))
        });
        problems.check(limit.is_some(), "limit", "invalid", "Enter 1 to 100");
        let place = after.as_ref().map(|text| list.read(text));
        let known = !matches!(place, Some(None));
        problems.check(known, "after", "invalid", WRONG_PLACE);
        match (limit, known) {
            (Some(limit), true) => {
                let after = place.flatten();
                Ok((list, PageRequest { after, limit }))
            }
            _ => Err(problems),
        }
    }

    pub(super) fn write(&self, place: &str) -> String {
        let bytes = self.0.iter().chain(place.as_bytes());
        bytes.map(|byte| format!("{byte:02x}")).collect()
    }

    fn read(&self, text: &str) -> Option<String> {
        if !text.is_ascii() || !text.len().is_multiple_of(2) {
            return None;
        }
        let bytes: Option<Vec<u8>> = (0..text.len())
            .step_by(2)
            .map(|at| u8::from_str_radix(&text[at..at + 2], 16).ok())
            .collect();
        let place = bytes?.strip_prefix(&self.0)?.to_vec();
        String::from_utf8(place).ok().filter(|p| !p.contains('\0'))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(parts: &[(&str, &str)]) -> Input {
        Input {
            address: parts
                .iter()
                .map(|&(name, value)| (name.to_owned(), value.to_owned()))
                .collect(),
            ..Input::default()
        }
    }

    #[test]
    fn a_page_knows_if_there_are_more() {
        let page = PageRequest {
            after: None,
            limit: 2,
        };
        let place = |n: &i32| *n;
        let made = |items| Page::new(items, &page, place);
        assert_eq!(made(vec![1, 2, 3]).next.as_deref(), Some("2"));
        assert_eq!(made(vec![1, 2, 3]).items, [1, 2]);
        assert_eq!(made(vec![1, 2]).next, None);
        assert_eq!(made(vec![]).next, None);
    }

    #[test]
    fn a_place_belongs_to_one_list_with_its_filters() {
        let open = |address, parts: &[(&str, &str)]| List::open(address, &mut input(parts));
        let (list, page) = open("/a", &[("size", "big")]).unwrap();
        assert_eq!((page.after, page.limit), (None, 50));
        let next = list.write("ä 12");
        let after = ("after", next.as_str());
        // Another limit is allowed.
        let same = open("/a", &[("size", "big"), after, ("limit", "100")]).unwrap();
        assert_eq!(same.1.after.as_deref(), Some("ä 12"));
        assert_eq!(same.1.limit, 100);
        for wrong in [
            open("/b", &[("size", "big"), after]),
            open("/a", &[("size", "small"), after]),
            open("/a", &[after]),
            open("/a", &[("after", "")]),
            open("/a", &[("after", "zz")]),
            open("/a", &[("after", "ää")]),
            open("/a", &[("after", "+1+1+1+1+1+1+1+1")]),
        ] {
            let problems = wrong.err().unwrap();
            let fields: Vec<_> = problems.iter().map(|p| &*p.field).collect();
            assert_eq!(fields, ["after"]);
        }
        for limit in ["0", "101", "-1", "x"] {
            assert!(open("/a", &[("limit", limit)]).is_err(), "{limit}");
        }
    }
}
