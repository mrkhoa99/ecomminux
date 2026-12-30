//! The files of a variant, and its limits.

use std::collections::HashSet;

use catalog::api::{delivery_kinds, variants};
use ecomminux_kernel::access::Access;
use ecomminux_kernel::command::{Command, CommandError, Problems, Tx, Version};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::api::{DOWNLOAD, EDIT, PRODUCT_FILE, VARIANT};
use crate::store::{self, Limits};

const MOST_FILES: usize = 100;
const MOST_DOWNLOADS: i32 = 1000;
/// Ten years.
const MOST_DAYS: i32 = 3650;

/// Replaces the files and the limits of a variant.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct SetFiles {
    pub variant: i64,
    /// The version that the caller read, or `None` if there was nothing.
    pub version: Option<Version>,
    /// The complete new list, in the new order: files that the variant has, and new ones that the caller has sent.
    pub files: Vec<i64>,
    /// How often a buyer can download each file, for each piece. `None` means no limit.
    pub downloads: Option<i32>,
    /// How many days after the order is confirmed. `None` means no limit.
    pub days: Option<i32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SavedFiles {
    /// Send it with the next change.
    pub version: Version,
}

impl SetFiles {
    fn check(&self) -> Result<Limits, CommandError> {
        let mut problems = Problems::default();
        let is_short = self.files.len() <= MOST_FILES;
        problems.check(is_short, "files", "too_many", "Send up to 100 files");
        let mut named = HashSet::new();
        for (place, file) in self.files.iter().enumerate() {
            let field = format!("files[{place}]");
            let is_new = named.insert(file);
            problems.check(is_new, &field, "repeated", "Name each file once");
        }
        for (field, value, most) in [
            ("downloads", self.downloads, MOST_DOWNLOADS),
            ("days", self.days, MOST_DAYS),
        ] {
            let is_valid = value.is_none_or(|value| (1..=most).contains(&value));
            let message = format!("Enter 1 to {most}, or nothing for no limit");
            problems.check(is_valid, field, "invalid", &message);
        }
        problems.into_result()?;
        Ok(Limits {
            downloads: self.downloads,
            days: self.days,
        })
    }

    async fn change_files(&self, tx: &mut Tx, old: &[i64]) -> Result<(), CommandError> {
        let mut problems = Problems::default();
        // All in one order, so that two callers with the same files cannot wait in a circle.
        let mut files: Vec<_> = self.files.iter().chain(old).copied().collect();
        files.sort_unstable();
        files.dedup();
        for file in files {
            let place = self.files.iter().position(|one| *one == file);
            let Some(place) = place else {
                tx.release_file(&PRODUCT_FILE, file).await?;
                continue;
            };
            if old.contains(&file) {
                continue;
            }
            let field = format!("files[{place}]");
            match tx.use_file(&PRODUCT_FILE, &field, file).await {
                Ok(_) if store::has_variant(tx.db(), file).await? => {
                    let message = "Another variant has this file, so send it again";
                    problems.add(field, "taken", message);
                }
                Err(CommandError::Invalid(found)) => {
                    for one in found.iter() {
                        problems.add(one.field.clone(), one.code, &one.message);
                    }
                }
                file => drop(file?),
            }
        }
        problems.into_result()
    }
}

impl Command for SetFiles {
    const NAME: &'static str = "download.set_files";
    const ACCESS: Access = Access::Needs(&EDIT);
    type Output = SavedFiles;

    async fn run(&self, tx: &mut Tx) -> Result<SavedFiles, CommandError> {
        let limits = self.check()?;
        let kinds = delivery_kinds(tx.hooks())?;
        let found = variants(tx.db(), &kinds, &[self.variant]).await?;
        let variant = found.first().ok_or(CommandError::NotFound("variant"))?;
        let old = store::lock_variant(tx.db(), self.variant).await?;
        // The files of a variant whose delivery was changed can still be removed.
        if old.is_none() && variant.delivery != Some(DOWNLOAD) {
            let problem = "only a variant with the delivery `download` can have files";
            return Err(CommandError::Conflict(problem));
        }
        let version = match (old, self.version) {
            (Some(old), Some(read)) => read.check(old)?,
            (None, None) => Version::new(1),
            (None, Some(_)) => return Err(CommandError::NotFound("files of the variant")),
            (Some(_), None) => {
                let problem = "somebody has set this already, so read it first";
                return Err(CommandError::Conflict(problem));
            }
        };
        let old_files = store::files(tx.db(), self.variant).await?;
        let old_limits = store::limits(tx.db(), self.variant).await?;
        if let Some(old) = old
            && old_files == self.files
            && old_limits == Some(limits)
        {
            tx.nothing_to_record();
            return Ok(SavedFiles { version: old });
        }
        self.change_files(tx, &old_files).await?;
        store::save_files(tx.db(), self.variant, version, &self.files).await?;
        if old_limits != Some(limits) {
            store::add_limits(tx.db(), self.variant, limits).await?;
        }
        let action = if old.is_none() { "created" } else { "edited" };
        tx.record(VARIANT, self.variant, action);
        Ok(SavedFiles { version })
    }
}
