//! A module that remembers how each command ended. Shared by several test files.

use std::sync::{Arc, Mutex};

use ecomminux_kernel::Module;
use ecomminux_kernel::record::{Ended, Recorder, Recording};
use sqlx::PgConnection;
use sqlx::postgres::PgPool;

/// Clones share what they remember.
#[derive(Clone, Default)]
pub(crate) struct Notes(Arc<Mutex<Vec<String>>>);

impl Notes {
    /// One line for each command since the last time, such as `shop.add_item by staff 1 for 1: saved`.
    pub(crate) fn take(&self) -> Vec<String> {
        std::mem::take(&mut *self.0.lock().unwrap())
    }

    fn add(&self, ended: &Ended<'_>) {
        let staff = ended.staff.map_or(String::new(), |id| format!(" for {id}"));
        let (command, caller, result) = (ended.command, ended.caller, ended.result);
        let line = format!("{command} by {caller}{staff}: {result}");
        self.0.lock().unwrap().push(line);
    }
}

impl Recorder for Notes {
    fn saved<'a>(
        &'a self,
        _: &'a mut PgConnection,
        ended: Ended<'a>,
    ) -> Recording<'a, Option<i64>> {
        self.add(&ended);
        Box::pin(async { Ok(None) })
    }

    fn failed<'a>(&'a self, _: &'a PgPool, ended: Ended<'a>, _: Option<i64>) -> Recording<'a, ()> {
        self.add(&ended);
        Box::pin(async { Ok(()) })
    }
}

impl Module for Notes {
    fn name(&self) -> &'static str {
        "notes"
    }
    fn recorder(&self) -> Option<Arc<dyn Recorder>> {
        Some(Arc::new(self.clone()))
    }
}
