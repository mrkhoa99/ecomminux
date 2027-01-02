//! Loads files in the background. Staff send a file or give its address, and a worker runs the same commands as a load over a
//! connection. Other modules use only [`api`].

pub mod api;
mod end;
mod fetch;
mod input;
mod keep;
mod nightly;
mod run;
mod saved;
mod show;
mod start;

use ecomminux_kernel::access::{Access, Permission};
use ecomminux_kernel::api::{Endpoint, Method, Read};
use ecomminux_kernel::command::CommandError;
use ecomminux_kernel::file::Accept;
use ecomminux_kernel::hook::Hook;
use ecomminux_kernel::job::JobKind;
use ecomminux_kernel::{Migrator, Module, Round};
use schedule::api::{Schedule, add_schedules};

/// The module, for the list in `main`.
pub struct Imports;

/// The file is there to be loaded. Whoever sent it has it already.
async fn nobody_reads(_: Read<i64>) -> Result<bool, CommandError> {
    Ok(false)
}

impl Module for Imports {
    fn name(&self) -> &'static str {
        "import"
    }
    fn needs(&self) -> &'static [&'static str] {
        &["schedule"]
    }
    fn permissions(&self) -> &'static [Permission] {
        &[api::VIEW, api::EDIT]
    }
    fn endpoints(&self) -> Vec<Endpoint> {
        let view = Access::Needs(&api::VIEW);
        vec![
            Endpoint::read(
                "/loads",
                "Lists the kinds of files that can be imported",
                view,
                show::loads,
            ),
            Endpoint::command::<api::StartImport>(
                Method::Post,
                "/imports",
                "Begins to import a file in the background",
            ),
            Endpoint::list(
                "/imports",
                "Lists the imports with their progress, the newest first",
                view,
                show::list,
            ),
            Endpoint::read(
                "/imports/{id}",
                "Shows one import with its progress",
                view,
                show::one,
            ),
            Endpoint::list(
                "/imports/{id}/refused",
                "Lists the lines of an import that were refused, and why",
                view,
                show::refused,
            ),
            Endpoint::command::<api::CancelImport>(
                Method::Post,
                "/imports/{id}/cancel",
                "Stops an import, and keeps what is done",
            ),
            Endpoint::list(
                "/saved",
                "Lists the saved imports, such as one that runs every night",
                view,
                saved::list,
            ),
            Endpoint::command::<api::AddSaved>(
                Method::Post,
                "/saved",
                "Saves an import, which can run every night",
            ),
            Endpoint::command::<api::EditSaved>(
                Method::Put,
                "/saved/{id}",
                "Changes a saved import",
            ),
            Endpoint::command::<api::RemoveSaved>(
                Method::Delete,
                "/saved/{id}",
                "Removes a saved import",
            ),
            Endpoint::command::<api::RunSaved>(
                Method::Post,
                "/saved/{id}/run",
                "Starts a saved import now",
            ),
        ]
    }
    fn file_kinds(&self) -> Vec<Accept> {
        vec![Accept::private(api::FILE, nobody_reads)]
    }
    fn hooks(&self) -> Vec<Hook> {
        vec![add_schedules(vec![
            Schedule::daily(
                3,
                0,
                &keep::RemoveOld,
                "Removes imports and their refused lines after 30 days",
            ),
            Schedule::daily(
                3,
                30,
                &nightly::Nightly,
                "Starts the saved imports of every night",
            ),
        ])]
    }
    fn jobs(&self) -> Vec<JobKind> {
        vec![
            JobKind::of::<fetch::Fetch>(),
            JobKind::of::<run::Load>(),
            JobKind::of::<nightly::Nightly>(),
            JobKind::of::<keep::RemoveOld>(),
        ]
    }
    fn rounds(&self) -> Vec<Round> {
        vec![Round::new("import.look", keep::EVERY, keep::look)]
    }
    fn migrations(&self) -> Option<Migrator> {
        Some(sqlx::migrate!())
    }
}
