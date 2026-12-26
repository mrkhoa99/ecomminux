//! Smaller copies of the images. A follower finds images without copies and adds a job for each.

use std::collections::BTreeSet;

use ecomminux_kernel::access::{Access, Caller};
use ecomminux_kernel::change::{Change, Follow};
use ecomminux_kernel::command::{Command, CommandError, Database, Tx};
use ecomminux_kernel::job::{Job, Work};
use serde::{Deserialize, Serialize};

use super::store;
use crate::api::{EDIT, PRODUCT_IMAGE};
use crate::commands::PRODUCT;
use crate::tags;

/// In pixels, for phones, tablets and large screens.
const WIDTHS: [u32; 4] = [320, 640, 1280, 1920];

/// To make all copies again after a change of [`WIDTHS`], count it up here and in the name of the
/// follower.
const RECIPE: i32 = 1;

/// How many products one step of the first run takes.
const AT_ONCE: i64 = 100;

pub(crate) struct FollowImages;

impl Follow for FollowImages {
    const NAME: &'static str = "catalog.image_copies_1";
    const KINDS: &'static [&'static str] = &[PRODUCT];
    type Update = AskForCopies;

    fn update(changes: &[Change]) -> AskForCopies {
        AskForCopies {
            products: changes.iter().map(|change| change.record_id).collect(),
            old_until: None,
        }
    }

    /// For the images that the shop already has.
    async fn build(database: &Database) -> Result<(), CommandError> {
        // Later ones are new, and come with their change.
        let newest = store::newest_image(database.read()).await?;
        let mut after = 0;
        loop {
            let products = store::with_images(database.read(), after, AT_ONCE).await?;
            let Some(last) = products.last() else {
                return Ok(());
            };
            after = *last;
            let ask = AskForCopies {
                products: products.into_iter().collect(),
                old_until: Some(newest),
            };
            let caller = Caller::system("catalog.image_copies");
            database.execute(&caller, &ask).await?;
        }
    }
}

/// Adds a job for each image of these products that has none yet.
pub(crate) struct AskForCopies {
    products: BTreeSet<i64>,
    /// Only for the images up to this one, as work that can wait.
    old_until: Option<i64>,
}

impl Command for AskForCopies {
    const NAME: &'static str = "catalog.ask_for_copies";
    const ACCESS: Access = Access::Needs(&EDIT);
    type Output = ();

    async fn run(&self, tx: &mut Tx) -> Result<(), CommandError> {
        tx.nothing_to_record();
        let products: Vec<_> = self.products.iter().copied().collect();
        for file in store::without_copies(tx.db(), &products, self.old_until, RECIPE).await? {
            // Old images have their own places on a worker, so a new one never waits for them.
            match self.old_until.is_some() {
                true => tx.add_job(&MakeOldCopies { file }).await?,
                false => tx.add_job(&MakeCopies { file }).await?,
            };
        }
        Ok(())
    }
}

#[derive(Serialize, Deserialize)]
pub(crate) struct MakeCopies {
    file: i64,
}

impl Job for MakeCopies {
    const NAME: &'static str = "catalog.make_copies";
    /// Each can need much memory and a whole processor.
    const AT_ONCE: u32 = 2;

    async fn run(&self, work: &Work) -> Result<(), CommandError> {
        make(work, self.file).await
    }
}

#[derive(Serialize, Deserialize)]
pub(crate) struct MakeOldCopies {
    file: i64,
}

impl Job for MakeOldCopies {
    const NAME: &'static str = "catalog.make_old_copies";
    const AT_ONCE: u32 = 1;

    async fn run(&self, work: &Work) -> Result<(), CommandError> {
        make(work, self.file).await
    }
}

async fn make(work: &Work, file: i64) -> Result<(), CommandError> {
    let copies = work.make_copies(&PRODUCT_IMAGE, file, &WIDTHS).await?;
    work.finish_with(&ConnectCopies { file, copies }).await
}

/// Shows the copies, all together.
struct ConnectCopies {
    file: i64,
    copies: Vec<i64>,
}

impl Command for ConnectCopies {
    const NAME: &'static str = "catalog.connect_copies";
    const ACCESS: Access = Access::Needs(&EDIT);
    type Output = ();

    async fn run(&self, tx: &mut Tx) -> Result<(), CommandError> {
        tx.nothing_to_record();
        let connected = tx.connect_copies(&PRODUCT_IMAGE, self.file, &self.copies);
        if connected.await? && !self.copies.is_empty() {
            // For those who keep their own copy of the products.
            for product in store::products_with(tx.db(), self.file).await? {
                tx.record(PRODUCT, product, "image_copies_made");
                tx.clear(tags::images(product));
            }
        }
        Ok(())
    }
}
