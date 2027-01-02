//! A module with slow loads and a quick job, for the tests.

#![allow(dead_code, reason = "each test program uses only a part")]

use ecomminux_kernel::Module;
use ecomminux_kernel::access::Access;
use ecomminux_kernel::api::{Endpoint, Load, LoadResult, Loaded, Method};
use ecomminux_kernel::command::{Command, CommandError, Database, Tx};
use ecomminux_kernel::job::{Job, JobKind, Work};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Three loads that are slow. A line can say how many milliseconds it needs.
#[derive(Serialize, Deserialize, JsonSchema)]
pub(crate) struct Slow<const N: u8> {
    key: String,
    wait: Option<i32>,
    /// The command itself finds that there is nothing to change.
    same: Option<bool>,
}

impl<const N: u8> Command for Slow<N> {
    const NAME: &'static str = ["office.a", "office.b", "office.c"][N as usize];
    const ACCESS: Access = Access::Public;
    type Output = Loaded;
    async fn run(&self, tx: &mut Tx) -> Result<Loaded, CommandError> {
        tx.nothing_to_record();
        let seconds = f64::from(self.wait.unwrap_or(10)) / 1000.0;
        let sleep = sqlx::query("SELECT pg_sleep($1)").bind(seconds);
        sleep.execute(tx.db()).await?;
        let result = match self.same {
            Some(true) => LoadResult::Unchanged,
            _ => LoadResult::Added,
        };
        Ok(Loaded { result, id: 1 })
    }
}

impl<const N: u8> Load for Slow<N> {
    fn key(&self) -> &str {
        &self.key
    }
    fn marks(&self) -> Vec<String> {
        vec![self.key.clone()]
    }
    async fn unchanged(_: &Database, lines: &[Self]) -> Result<Vec<Option<i64>>, CommandError> {
        Ok(lines.iter().map(|_| None).collect())
    }
}

#[derive(Serialize, Deserialize)]
struct Quick;

impl Job for Quick {
    const NAME: &'static str = "office.quick";
    async fn run(&self, work: &Work) -> Result<(), CommandError> {
        work.finish_with(&Nothing).await
    }
}

struct Nothing;

impl Command for Nothing {
    const NAME: &'static str = "office.nothing";
    const ACCESS: Access = Access::Public;
    type Output = ();
    async fn run(&self, tx: &mut Tx) -> Result<(), CommandError> {
        tx.nothing_to_record();
        Ok(())
    }
}

pub(crate) struct AddQuick;

impl Command for AddQuick {
    const NAME: &'static str = "office.add_quick";
    const ACCESS: Access = Access::Public;
    type Output = i64;
    async fn run(&self, tx: &mut Tx) -> Result<i64, CommandError> {
        tx.nothing_to_record();
        tx.add_job(&Quick).await
    }
}

pub(crate) struct Office;

impl Module for Office {
    fn name(&self) -> &'static str {
        "office"
    }
    fn endpoints(&self) -> Vec<Endpoint> {
        vec![
            Endpoint::file::<Slow<0>>(Method::Post, "/a", "Is only for tests"),
            Endpoint::file::<Slow<1>>(Method::Post, "/b", "Is only for tests"),
            Endpoint::file::<Slow<2>>(Method::Post, "/c", "Is only for tests"),
        ]
    }
    fn jobs(&self) -> Vec<JobKind> {
        vec![JobKind::of::<Quick>()]
    }
}
