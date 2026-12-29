//! The catalog: what a shop sells. Other modules use only [`api`].

pub mod api;
mod attribute;
mod category;
mod commands;
mod delivery;
mod endpoints;
mod image;
mod label;
mod language;
mod load;
mod market;
mod product;
mod product_type;
mod queries;
mod shop;
mod special;
mod store;
mod tags;
mod variant;

use ecomminux_kernel::access::Permission;
use ecomminux_kernel::api::Endpoint;
use ecomminux_kernel::change::Follower;
use ecomminux_kernel::file::Accept;
use ecomminux_kernel::hook::Place;
use ecomminux_kernel::job::JobKind;
use ecomminux_kernel::{Migrator, Module};

use image::copies::{FollowImages, MakeCopies, MakeOldCopies};
use load::images::FetchImage;

/// The module, for the list in `main`.
pub struct Catalog;

impl Module for Catalog {
    fn name(&self) -> &'static str {
        "catalog"
    }
    fn permissions(&self) -> &'static [Permission] {
        &[
            api::VIEW,
            api::EDIT,
            api::MANAGE_ATTRIBUTES,
            api::MANAGE_CATEGORIES,
            api::MANAGE_MARKETS,
        ]
    }
    fn endpoints(&self) -> Vec<Endpoint> {
        endpoints::all()
    }
    fn file_kinds(&self) -> Vec<Accept> {
        vec![Accept::public(api::PRODUCT_IMAGE)]
    }
    fn jobs(&self) -> Vec<JobKind> {
        vec![
            JobKind::of::<MakeCopies>(),
            JobKind::of::<MakeOldCopies>(),
            JobKind::of::<FetchImage>(),
        ]
    }
    fn followers(&self) -> Vec<Follower> {
        vec![Follower::of::<FollowImages>()]
    }
    fn places(&self) -> Vec<Place> {
        vec![
            api::BEFORE_CHANGE_CURRENCY.into(),
            api::BEFORE_SAVE_PRODUCT.into(),
            api::BEFORE_SAVE_SPECIAL_VALUES.into(),
            delivery::DELIVERY_KINDS.into(),
        ]
    }
    fn migrations(&self) -> Option<Migrator> {
        Some(sqlx::migrate!())
    }
}
