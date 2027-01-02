//! Reads whose answers are kept, and given to everybody who asks the same.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use schemars::JsonSchema;
use serde::Serialize;
use serde::de::DeserializeOwned;

use super::page::List;
use super::{Endpoint, Kind, Method, Page, PageRequest, Reply, Request, output};
use crate::access::Access;
use crate::cache::Answer;
use crate::command::{CommandError, Database};

/// What a shared read gets. The caller is left out on purpose, because others get the same answer.
pub struct SharedRead<I> {
    pub database: Database,
    pub input: I,
    notes: Notes,
}

/// What an answer says about itself while it is made.
type Notes = Arc<Mutex<Note>>;

#[derive(Default)]
struct Note {
    tags: Vec<String>,
    good_for: Option<Duration>,
}

impl<I> SharedRead<I> {
    /// The answer is made again after a command has cleared this tag, see
    /// [`Tx::clear`](crate::command::Tx::clear). An answer that depends on nothing is an error.
    pub fn depends_on(&self, tag: impl Into<String>) {
        self.note().tags.push(tag.into());
    }

    /// The answer is right only for this time from now on, such as a price until midnight. The shortest time counts.
    /// Without a call, it is right until a tag is cleared.
    pub fn good_for(&self, time: Duration) {
        let mut note = self.note();
        note.good_for = Some(note.good_for.map_or(time, |other| other.min(time)));
    }

    fn note(&self) -> MutexGuard<'_, Note> {
        self.notes.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Endpoint {
    /// Like [`read`](Self::read), but public, and with answers that are kept. An answer can be one second
    /// old, so it is not for a cart, for stock, or for a price in the checkout.
    pub fn shared_read<I, O, F, W>(address: &'static str, does: &'static str, read: F) -> Self
    where
        I: DeserializeOwned + JsonSchema + Send + 'static,
        O: Serialize + JsonSchema + Send,
        F: Fn(SharedRead<I>) -> W + Send + Sync + 'static,
        W: Future<Output = Result<O, CommandError>> + Send + 'static,
    {
        let read = Arc::new(read);
        let run = move |request: Request| {
            let read = Arc::clone(&read);
            async move {
                kept(request, |request, notes| async move {
                    let output = read(shared(request, notes)?).await?;
                    output::write(&output)
                })
                .await
            }
        };
        Self::new(Method::Get, address, does, Access::Public, Kind::Read, run).shaped::<I, O>()
    }

    /// Like [`list`](Self::list), but public, and with answers that are kept, see
    /// [`shared_read`](Self::shared_read).
    pub fn shared_list<I, O, F, W>(address: &'static str, does: &'static str, read: F) -> Self
    where
        I: DeserializeOwned + JsonSchema + Send + 'static,
        O: Serialize + JsonSchema + Send,
        F: Fn(SharedRead<I>, PageRequest) -> W + Send + Sync + 'static,
        W: Future<Output = Result<Page<O>, CommandError>> + Send + 'static,
    {
        let read = Arc::new(read);
        let run = move |request: Request| {
            let read = Arc::clone(&read);
            async move {
                kept(request, |mut request, notes| async move {
                    let opened = List::open(address, &mut request.input);
                    let (list, page) = opened.map_err(CommandError::Invalid)?;
                    let mut page = read(shared(request, notes)?, page).await?;
                    page.next = page.next.map(|place| list.write(&place));
                    output::write(&page)
                })
                .await
            }
        };
        Self::new(Method::Get, address, does, Access::Public, Kind::Read, run).list_of::<I, O>()
    }
}

/// Gives the kept answer, or makes it. Its name is the whole address with all fields.
async fn kept<F>(
    request: Request,
    make: impl FnOnce(Request, Notes) -> F + Send,
) -> Result<Reply, CommandError>
where
    F: Future<Output = Result<Vec<u8>, CommandError>> + Send,
{
    let address = Arc::clone(&request.address);
    let name = serde_json::json!([&*address, request.input.address]).to_string();
    let database = request.database.clone();
    let body = database.cached(&name, || async {
        let notes = Notes::default();
        let body = make(request, Arc::clone(&notes)).await?;
        let note = std::mem::take(&mut *notes.lock().unwrap_or_else(PoisonError::into_inner));
        let Note { tags, good_for } = note;
        if tags.is_empty() {
            let text = format!("{address} does not say what its answer depends on");
            return Err(CommandError::internal(text));
        }
        Ok(Answer {
            body,
            tags,
            good_for,
        })
    });
    Ok(Reply {
        body: body.await?,
        repeated: false,
        shared: true,
    })
}

fn shared<I: DeserializeOwned>(
    request: Request,
    notes: Notes,
) -> Result<SharedRead<I>, CommandError> {
    Ok(SharedRead {
        input: request.input.read().map_err(CommandError::Invalid)?,
        database: request.database,
        notes,
    })
}
