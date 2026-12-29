use std::sync::Arc;

use sqlx::migrate::Migrator;

use crate::access::{Gatekeeper, Permission, Sessions};
use crate::api::Endpoint;
use crate::change::Follower;
use crate::file::Accept;
use crate::hook::{Hook, Place};
use crate::index::IndexKind;
use crate::job::{JobFollower, JobKind};
use crate::operator::OperatorCommand;
use crate::record::Recorder;
use crate::registry::Registry;
use crate::report::Reporter;
use crate::round::Round;
use crate::service::{Offer, Replacement};

/// A named part of the platform with its own storage.
pub trait Module: Send + Sync + 'static {
    /// A unique name. It is also the name of the module's PostgreSQL schema, so it must be 1 to 40
    /// lowercase letters, digits or underscores, and start with a letter.
    fn name(&self) -> &'static str;

    /// The names of the modules that must be set up before this one.
    fn needs(&self) -> &'static [&'static str] {
        &[]
    }

    /// The permissions that the module's commands and reads need. Each name starts with the name of the
    /// module, such as `catalog.edit`.
    fn permissions(&self) -> &'static [Permission] {
        &[]
    }

    /// What clients can call, below `/v1/<module>`, or below `/v1/admin/<module>` if it needs a permission.
    fn endpoints(&self) -> Vec<Endpoint> {
        Vec::new()
    }

    /// Where other modules can add a check or adjust a value.
    fn places(&self) -> Vec<Place> {
        Vec::new()
    }

    /// What this module adds at the places of other modules. All hooks run in the order of the modules
    /// in the project, but a module always comes after those that it needs.
    fn hooks(&self) -> Vec<Hook> {
        Vec::new()
    }

    /// What another module can replace as a whole, each with the implementation of this module.
    fn services(&self) -> Vec<Offer> {
        Vec::new()
    }

    /// Implementations that this module brings for services of other modules. Two for one service stop
    /// the start. This is called once, also for commands that only print something, so it must not
    /// connect to anything.
    fn replacements(&self) -> Vec<Replacement> {
        Vec::new()
    }

    /// The kinds of files that the module accepts. Clients send them to `/v1/admin/<module>/files/<kind>`.
    fn file_kinds(&self) -> Vec<Accept> {
        Vec::new()
    }

    /// The background work that the module's commands can add, with
    /// [`Tx::add_job`](crate::command::Tx::add_job).
    fn jobs(&self) -> Vec<JobKind> {
        Vec::new()
    }

    /// Is told how the jobs go that were added with [`Tx::add_followed_job`](crate::command::Tx::add_followed_job). Two modules
    /// with one stop the start.
    fn follower_of_jobs(&self) -> Option<Arc<dyn JobFollower>> {
        None
    }

    /// What every worker does again and again.
    fn rounds(&self) -> Vec<Round> {
        Vec::new()
    }

    /// The work that the module does for every change of some records.
    fn followers(&self) -> Vec<Follower> {
        Vec::new()
    }

    /// Copies of data for fast reading, which the platform keeps up to date.
    fn indexes(&self) -> Vec<IndexKind> {
        Vec::new()
    }

    /// Keeps a record of who did what. Two modules with one stop the start.
    fn recorder(&self) -> Option<Arc<dyn Recorder>> {
        None
    }

    /// Knows staff, apps and agents, and what they may do. Two modules with one stop the start. Without one, they are all
    /// refused.
    fn gatekeeper(&self) -> Option<Arc<dyn Gatekeeper>> {
        None
    }

    /// Knows which customers are signed in. Two modules with one stop the start. Without one, every session is refused.
    fn sessions(&self) -> Option<Arc<dyn Sessions>> {
        None
    }

    /// Sends errors and warnings to another service. Two modules with one stop the start.
    fn reporter(&self) -> Option<Arc<dyn Reporter>> {
        None
    }

    /// The type of the module. Its crate is one whose log lines we know, see [`Report`](crate::report::Report).
    #[doc(hidden)]
    fn source(&self) -> &'static str {
        std::any::type_name::<Self>()
    }

    /// What operators can type after the name of the program, such as `audit`.
    fn operator_commands(&self) -> Vec<OperatorCommand> {
        Vec::new()
    }

    /// Looks at the whole project before it starts, for example at what other modules have added at the places of this one.
    /// An error stops the start, and should name what is wrong.
    fn check(&self, _registry: &Registry) -> Result<(), String> {
        Ok(())
    }

    /// The module's storage changes, usually `Some(sqlx::migrate!())`.
    fn migrations(&self) -> Option<Migrator> {
        None
    }
}
