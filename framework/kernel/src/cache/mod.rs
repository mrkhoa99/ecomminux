//! Keeps answers that take long to make. An answer has tags, such as `catalog.product:12`. A command that
//! changes the product clears the tag, and the answer is gone on every copy of the program.

mod follow;
mod store;

use std::fmt;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use serde::Serialize;

use crate::command::{CommandError, Database};
use store::{Moment, State, Store, Turn};

/// What a module gives to keep.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Answer {
    pub body: Vec<u8>,
    /// Everything that the answer was made from. Clearing one of them removes it.
    pub tags: Vec<String>,
    /// For how long it is right, if time alone changes it, such as a price until midnight. It counts from the
    /// moment when somebody began to make the answer.
    pub good_for: Option<Duration>,
}

/// The answers of one copy of the program. Clones share them.
#[derive(Clone)]
pub struct Cache {
    store: Arc<Mutex<Store>>,
}

/// How the cache of this copy works, for operators.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct CacheStatus {
    /// False while this copy does not know the latest clears. Then it gives no kept answers.
    pub works: bool,
    pub answers: usize,
    pub megabytes: usize,
    /// How often an answer was there, since the start of this copy.
    pub found: u64,
    /// How often one had to be made.
    pub made: u64,
}

impl Cache {
    /// Keeps answers up to this size together. With 0, it keeps none. It works only while something runs
    /// [`follow`](Self::follow).
    pub fn new(bytes: usize) -> Self {
        let store = Arc::new(Mutex::new(Store::new(bytes)));
        Self { store }
    }

    pub fn status(&self) -> CacheStatus {
        self.store().status()
    }

    /// Nothing in there can be half done, so a panic elsewhere does not matter.
    fn store(&self) -> MutexGuard<'_, Store> {
        self.store.lock().unwrap_or_else(PoisonError::into_inner)
    }

    async fn get<F>(
        &self,
        name: &str,
        make: impl FnOnce() -> F + Send,
    ) -> Result<Arc<[u8]>, CommandError>
    where
        F: Future<Output = Result<Answer, CommandError>> + Send,
    {
        let turn = {
            let mut store = self.store();
            if let Some(body) = store.find(name) {
                return Ok(body);
            }
            store.take_turn(name)
        };
        let Some(turn) = turn else {
            return self.only_make(make).await;
        };
        let place = Place {
            cache: self,
            name,
            turn,
        };
        // The others wait here, until the first one has the answer or leaves.
        let mut state = place.turn.lock().await;
        let before = {
            let mut store = self.store();
            if let Some(body) = store.find(name) {
                return Ok(body);
            }
            match &*state {
                State::Open => {
                    store.count_made();
                    Some(store.last_look())
                }
                State::Made(began, body) if began.is_recent() => {
                    store.count_found();
                    return Ok(Arc::clone(body));
                }
                State::Made(..) | State::Failed => None,
            }
        };
        let Some(before) = before else {
            drop(state);
            return self.only_make(make).await;
        };
        let began = Moment::now();
        let result = make().await;
        let mut store = self.store();
        store.end_turn(name, &place.turn);
        match result {
            Ok(answer) => {
                let body: Arc<[u8]> = answer.body.into();
                store.keep(name, &body, answer.tags, answer.good_for, (began, before));
                *state = State::Made(began, Arc::clone(&body));
                Ok(body)
            }
            Err(error) => {
                *state = State::Failed;
                Err(error)
            }
        }
    }

    async fn only_make<F>(&self, make: impl FnOnce() -> F + Send) -> Result<Arc<[u8]>, CommandError>
    where
        F: Future<Output = Result<Answer, CommandError>> + Send,
    {
        self.store().count_made();
        Ok(make().await?.body.into())
    }
}

/// One of those who want an answer that is not there. If all leave, the turn ends.
struct Place<'a> {
    cache: &'a Cache,
    name: &'a str,
    turn: Turn,
}

impl Drop for Place<'_> {
    fn drop(&mut self) {
        self.cache.store().leave(self.name, &self.turn);
    }
}

impl fmt::Debug for Cache {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Cache({:?})", self.status())
    }
}

impl Database {
    /// Gives the kept answer with this name, or makes it and keeps it. The name must have everything that
    /// the answer depends on, such as the language, and `make` must load all data itself.
    ///
    /// The answer can be up to one second old. So never use it for a cart, for stock, or for a price in the
    /// checkout.
    pub async fn cached<F>(
        &self,
        name: &str,
        make: impl FnOnce() -> F + Send,
    ) -> Result<Arc<[u8]>, CommandError>
    where
        F: Future<Output = Result<Answer, CommandError>> + Send,
    {
        match self.cache() {
            Some(cache) => cache.get(name, make).await,
            None => Ok(make().await?.body.into()),
        }
    }
}
