//! The languages of the shop. The database is only in `store`.

mod code;
pub(crate) mod store;

use ecomminux_kernel::command::Version;
use schemars::JsonSchema;
use serde::Serialize;

use crate::product::Found;

pub(crate) use code::usual_code;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, sqlx::FromRow, JsonSchema)]
pub(crate) struct Language {
    pub(crate) id: i64,
    pub(crate) version: Version,
    pub(crate) code: String,
    pub(crate) name: String,
    /// The normal values of products are in this language.
    pub(crate) main: bool,
}

/// All languages of the shop.
pub(crate) struct Languages(pub(crate) Vec<Language>);

impl Languages {
    /// `None` only if the shop has no languages.
    pub(crate) fn main(&self) -> Option<&Language> {
        self.0.iter().find(|language| language.main)
    }

    pub(crate) fn is_main(&self, code: Option<&str>) -> bool {
        let usual = code.and_then(usual_code);
        self.main()
            .is_some_and(|main| Some(&main.code) == usual.as_ref())
    }

    /// The language that a request names in `field`, or `None` for the main one. An unknown one is
    /// noted.
    pub(crate) fn other_than_main(
        &self,
        code: Option<&str>,
        field: &str,
        found: &mut Found,
    ) -> Option<&Language> {
        let usual = usual_code(code?);
        let language = self.0.iter().find(|own| Some(&own.code) == usual.as_ref());
        if language.is_none() {
            found.add(field, "unknown", "The shop does not have this language");
        }
        language.filter(|language| !language.main)
    }

    /// The language that a request names in `field`, if it is not the main one. Everything else is
    /// noted.
    pub(crate) fn to_translate(
        &self,
        code: &str,
        field: &str,
        found: &mut Found,
    ) -> Option<&Language> {
        if self.is_main(Some(code)) {
            let message = "This is the main language, and only the others have translations";
            found.add(field, "invalid", message);
        }
        self.other_than_main(Some(code), field, found)
    }
}
